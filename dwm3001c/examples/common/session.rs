//! A ranging session with `uwb-session`, for the examples that do it. [`Driver`] does
//! what a session asks for with the radio, and logs how the rounds went.
//!
//! There is a round every 200 ms. It has up to six frames, 2 ms apart:
//!
//! 1. The controller sends the control message, which says what comes next.
//! 2. The controller sends the initiation.
//! 3. The controlee sends the response.
//! 4. The controller sends the final.
//! 5. The controller sends a report with its times.
//! 6. The controlee sends a report with the time of flight.
//!
//! Frames 2 to 4 are only a scrambled timestamp sequence (STS) without data (SP3), and
//! the others are data without an STS (SP0).
// Each example uses one side.
#![allow(dead_code)]

use core::fmt::Debug;
use core::future::pending;
use core::time::Duration;

use dw3110::{BadFrame, Config, Dw3110, Error, Signal, Start, StsLength, Ticks, Timeout};
use embassy_time::Timer;
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::digital::Wait;
use embedded_hal_async::spi::SpiDevice;
use uwb_session::{
    Addresses, Aes128, Channel, End, FrameStart, Instant, Outcome, Params, PreambleCode,
    RadioSettings, Rmarker, RoundReport, Session, Sfd, Step, VUpper, Window,
};

/// Logging takes time, so only do it if the next step is at least this far away.
const TIME_TO_LOG: i64 = Ticks::from_micros(10_000).get() as i64;
/// More than the longest frame takes.
const FRAME_TIME: Duration = Duration::from_micros(300);

/// Both boards need the same session. It borrows what does its AES.
///
/// These are the defaults of `INITF` and `RESPF` in the CLI firmware of Qorvo's SDK
/// (DW3_QM33_SDK 1.1.0), so either example also works with a board that runs that.
pub fn session<A: Aes128>(aes: &mut A) -> Session<&mut A> {
    let addresses = Addresses {
        controller: 0,
        controlee: 1,
    };
    let mut params = Params::new(42, Channel::Ch9, PreambleCode::Code10, addresses);
    params.slots_per_round = 25;
    params.v_upper = VUpper([1, 2, 3, 4, 5, 6, 7, 8]);
    Session::with_aes(params, aes).expect("wrong parameters")
}

fn radio_config(settings: RadioSettings) -> Config {
    // The session has only one value for these so far.
    assert_eq!(settings.preamble_symbols, 64);
    assert_eq!(settings.data_kbps, 6810);
    assert_eq!(settings.sts_units, 64);
    Config {
        channel: match settings.channel {
            Channel::Ch5 => dw3110::Channel::Ch5,
            Channel::Ch9 => dw3110::Channel::Ch9,
        },
        preamble_code: match settings.preamble_code {
            PreambleCode::Code9 => dw3110::PreambleCode::Code9,
            PreambleCode::Code10 => dw3110::PreambleCode::Code10,
            PreambleCode::Code11 => dw3110::PreambleCode::Code11,
            PreambleCode::Code12 => dw3110::PreambleCode::Code12,
        },
        preamble_length: dw3110::PreambleLength::Symbols64,
        sfd: match settings.sfd {
            Sfd::Ieee802154a => dw3110::Sfd::Ieee802154a,
            Sfd::Ieee802154z => dw3110::Sfd::Ieee802154z,
        },
        data_rate: dw3110::DataRate::Mbps6_8,
        fast_header: settings.fast_header,
        sts: Some(StsLength::Units64),
        // The session checks the addresses itself.
        address: None,
        ..Config::default()
    }
}

/// Does the steps of a session, and logs the rounds.
pub struct Driver<S, I, D> {
    radio: Dw3110<S, I, D>,
    buffer: [u8; 125],
    log: Log,
}

impl<S: SpiDevice, I: Wait, D: DelayNs> Driver<S, I, D> {
    /// Sets up the radio, which was just reset.
    pub async fn new(mut radio: Dw3110<S, I, D>, settings: RadioSettings) -> Self {
        radio
            .init(radio_config(settings))
            .await
            .expect("init failed");
        radio.set_data_sts(false).await.expect("init failed");
        defmt::info!("DW3110 ready");
        Self {
            radio,
            buffer: [0; 125],
            log: Log::default(),
        }
    }

    /// When to start a session: 5 ms from now.
    pub async fn soon(&mut self) -> FrameStart {
        let now = self.now().await;
        FrameStart(Instant::from_rctu(
            now.rctu() + Ticks::from_micros(5000).get(),
        ))
    }

    /// Does one step.
    pub async fn take(&mut self, step: Step) -> Outcome<'_> {
        let start = match &step {
            Step::Send { at, .. } | Step::SendSts { at, .. } => Some(at.frame_start().0),
            Step::Receive { window } | Step::ReceiveSts { window, .. } => Some(window.open),
            Step::Search { .. } | Step::Wait { .. } | Step::Finished(_) => None,
        };
        // Reading the clock takes two short transfers.
        let spare = match start {
            Some(start) => Some(ticks_until(start, self.now().await)),
            None => None,
        };
        self.log.before(&step, spare);

        match step {
            Step::Send { frame, at } => {
                let sent = self.radio.transmit(&frame, start_at(at.0)).await;
                self.sent(sent)
            }
            Step::SendSts { sts, at } => {
                self.load_sts(sts.key, sts.v).await;
                let sent = self.radio.transmit_sts(start_at(at.0)).await;
                self.sent(sent)
            }
            Step::Receive { window } => self.receive(window, true).await,
            Step::ReceiveSts { sts, window } => {
                self.load_sts(sts.key, sts.v).await;
                self.receive(window, false).await
            }
            Step::Search { until } => self.search(until).await,
            Step::Wait { until } => {
                self.sleep_until(until).await;
                Outcome::Waited
            }
            Step::Finished(_) => Outcome::Nothing,
        }
    }

    /// Logs this round, as soon as there is time for it.
    pub fn log(&mut self, round: Option<RoundReport>) {
        if round.is_some() {
            self.log.round = round;
        }
    }

    /// Logs what is left when the session is over.
    pub fn finish(&mut self, end: End) {
        self.log.write(&Step::Finished(end));
        defmt::info!("the session is over: {}", end);
    }

    async fn load_sts(&mut self, key: [u8; 16], v: u128) {
        self.radio.set_sts(&key, v).await.expect("no STS");
    }

    fn sent(
        &mut self,
        result: Result<dw3110::Instant, Error<S::Error, I::Error>>,
    ) -> Outcome<'static> {
        match result {
            Ok(at) => Outcome::Sent { at: rmarker(at) },
            Err(error) => self.log.problem(error),
        }
    }

    /// Receives a frame with data, or only an STS.
    async fn receive(&mut self, window: Window, data: bool) -> Outcome<'_> {
        let mut start = start_at(window.open);
        let mut length = window.length();
        let result = loop {
            let length_time = Duration::from(Ticks::new(length));
            let timeout = Timeout {
                start: Some(length_time),
                frame: Some(length_time + FRAME_TIME),
            };
            let result = if data {
                let frame = self.radio.receive(&mut self.buffer, start, timeout).await;
                frame.map(|frame| (frame.received_at, frame.signal, frame.payload.len()))
            } else {
                let frame = self.radio.receive_sts(start, timeout).await;
                frame.map(|frame| (frame.received_at, frame.signal, 0))
            };
            if !matches!((&result, start), (Err(Error::StartPassed), Start::At(_))) {
                break result;
            }
            // The window is open already, so listen for the rest of it.
            let left = ticks_until(window.close, self.now().await);
            if left <= 0 {
                break result;
            }
            start = Start::Now;
            length = left as u64;
        };
        match result {
            Ok((at, signal, length)) => {
                self.log.signal = Some(signal);
                let at = rmarker(at);
                if data {
                    let frame = &self.buffer[..length];
                    Outcome::Received { at, frame }
                } else {
                    Outcome::ReceivedSts { at }
                }
            }
            Err(error) => self.log.problem(error),
        }
    }

    /// Listens until a frame comes, or until this time.
    async fn search(&mut self, until: Option<Instant>) -> Outcome<'_> {
        let left = match until {
            Some(until) => Some(ticks_until(until, self.now().await)),
            None => None,
        };
        let stop = async {
            match left {
                Some(left) => sleep(left).await,
                None => pending().await,
            }
        };
        let frame = self
            .radio
            .receive_until(&mut self.buffer, Start::Now, stop)
            .await;
        match frame {
            Ok(Some(frame)) => {
                self.log.heard = Some(Heard::Frame(frame.payload.len()));
                self.log.signal = Some(frame.signal);
                Outcome::Received {
                    at: rmarker(frame.received_at),
                    frame: frame.payload,
                }
            }
            Ok(None) => Outcome::Nothing,
            Err(error) => {
                let outcome = self.log.problem(error);
                self.log.heard = self.log.bad_frame.map(Heard::Bad);
                outcome
            }
        }
    }

    async fn sleep_until(&mut self, time: Instant) {
        let left = ticks_until(time, self.now().await);
        sleep(left).await;
    }

    async fn now(&mut self) -> Instant {
        let now = self.radio.now().await.expect("the radio failed");
        Instant::from_rctu(now.ticks())
    }
}

/// What to log when there is time.
#[derive(Default)]
struct Log {
    round: Option<RoundReport>,
    /// Why the radio dropped the last bad frame.
    bad_frame: Option<BadFrame>,
    /// Of the last good frame.
    signal: Option<Signal>,
    /// How long before each step of the round this board began to set it up, in
    /// microseconds. That takes some of this time, so it must not get close to zero. If a
    /// step came again, because of another frame, it is below zero.
    spare: [i32; 8],
    steps: usize,
    searching: bool,
    /// What came in during the search.
    heard: Option<Heard>,
}

enum Heard {
    Frame(usize),
    Bad(BadFrame),
}

impl Log {
    /// Logs what is over, if there is time before this step. `spare` is that time.
    fn before(&mut self, step: &Step, spare: Option<i64>) {
        if spare.is_none_or(|spare| spare >= TIME_TO_LOG) {
            self.write(step);
        }
        if let (Some(spare), Some(entry)) = (spare, self.spare.get_mut(self.steps)) {
            *entry = micros(spare) as i32;
            self.steps += 1;
        }
    }

    fn write(&mut self, step: &Step) {
        let searching = matches!(step, Step::Search { .. });
        match self.heard.take() {
            // The search goes on, so this was not what it looked for.
            Some(Heard::Frame(length)) if searching => {
                defmt::warn!("ignored a frame of {} bytes", length);
            }
            Some(Heard::Bad(kind)) => defmt::warn!("heard a bad frame: {}", kind),
            _ => {}
        }
        match (self.searching, searching) {
            (false, true) => defmt::info!("searching for the controller"),
            (true, false) => defmt::info!("found the controller"),
            _ => {}
        }
        self.searching = searching;

        if let Some(RoundReport { block, result, .. }) = self.round.take() {
            match result {
                Ok(result) => match result.time_of_flight {
                    Some(time) => defmt::info!("block {}: {} m", block, time.metres()),
                    None => defmt::warn!("block {}: the controlee sent no result", block),
                },
                Err(failure) => {
                    defmt::warn!(
                        "block {}: {} failed: {}",
                        block,
                        failure.message,
                        failure.cause
                    );
                    if let Some(kind) = self.bad_frame {
                        defmt::warn!("  the last bad frame: {}", kind);
                    }
                }
            }
            defmt::info!("  microseconds to spare: {}", self.spare[..self.steps]);
            if let Some(signal) = self.signal {
                defmt::info!(
                    "  the last good frame: {} dBm, first path {} dBm",
                    signal.power_dbm(),
                    signal.first_path_dbm()
                );
            }
        }
        self.bad_frame = None;
        self.signal = None;
        self.steps = 0;
    }

    /// Sorts out what can go wrong with a frame. Anything else means that the radio
    /// does not work.
    fn problem<S: Debug, I: Debug>(&mut self, error: Error<S, I>) -> Outcome<'static> {
        match error {
            Error::Timeout => Outcome::Nothing,
            Error::BadFrame(kind) => {
                self.bad_frame = Some(kind);
                Outcome::Damaged
            }
            Error::StartPassed => Outcome::TooLate,
            error => defmt::panic!("the radio failed: {}", defmt::Debug2Format(&error)),
        }
    }
}

/// The time from `now` until `time`. It is negative if that is over. The clock wraps, so
/// this only works for times that are less than 8 seconds away.
fn ticks_until(time: Instant, now: Instant) -> i64 {
    let ticks = time.since(now) as i64;
    if ticks < 1 << 39 {
        ticks
    } else {
        ticks - (1 << 40)
    }
}

fn micros(ticks: i64) -> i64 {
    ticks * 10 / 638_976
}

async fn sleep(ticks: i64) {
    Timer::after_micros(micros(ticks).max(0) as u64).await;
}

/// `uwb-session` and `dw3110` have the same clock, in the same unit.
fn start_at(at: Instant) -> Start {
    Start::At(dw3110::Instant::from_ticks(at.rctu()))
}

fn rmarker(at: dw3110::Instant) -> Rmarker {
    Rmarker(Instant::from_rctu(at.ticks()))
}
