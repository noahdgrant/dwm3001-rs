//! Secure ranging, for the examples that do it. [`initiate`] and [`respond`] are the
//! two sides of one measurement.
//!
//! Each measurement takes five frames:
//!
//! 1. The initiator sends a hello with random bytes.
//! 2. The responder sends a welcome with its own random bytes. Together with a
//!    secret that both boards know, they give new keys for this measurement.
//! 3. The initiator sends a poll.
//! 4. The responder sends an answer.
//! 5. The initiator sends a report with its own times.
//!
//! Two things protect the last three frames. The scrambled timestamp sequence
//! (STS) protects *when* a frame arrives. The tag at the end of each frame
//! protects *what it says*: without that, an attacker could change the times in
//! the report.
//!
//! Only the responder learns the distance. The initiator would need the clock
//! offset for that, and the STS does not protect it.
// Each example uses one side.
#![allow(dead_code)]

use core::fmt::Debug;
use core::future::Future;
use core::time::Duration;

use aes::Aes128;
use cmac::{Cmac, KeyInit, Mac};
use dw3110::{
    BadFrame, Config, Dw3110, Error, Frame, PreambleLength, Start, StsLength, Ticks, ranging,
};
use embassy_time::Timer;
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::digital::Wait;
use embedded_hal_async::spi::SpiDevice;

/// The STS key for the first two frames. It can be public, because nothing uses
/// their receive times.
const SETUP_KEY: [u8; 16] = [0; 16];

/// From receiving a frame to sending the answer. This has to cover checking one
/// frame and signing the next.
const REPLY_TIME: Ticks = Ticks::from_micros(3000);
/// How long to wait for an answer.
const TIMEOUT: Duration = Duration::from_millis(20);

const HELLO: u8 = 1;
const WELCOME: u8 = 2;
const POLL: u8 = 3;
const ANSWER: u8 = 4;
const REPORT: u8 = 5;

const TAG: usize = 8;

/// What both boards know, and nobody else.
pub type Secret = [u8; 16];

/// Random bytes that make every measurement different. Never use them twice.
pub type Random = [u8; 16];

/// Why a measurement failed. The next one may well work.
#[derive(Clone, Copy, Debug, defmt::Format)]
pub enum Problem {
    /// The other board did not answer.
    NoAnswer,
    /// A frame came in damaged, or with the wrong STS.
    BadFrame(BadFrame),
    /// A frame came from a board that does not know the secret.
    WrongSecret,
    /// This board took too long.
    TooLate,
}

pub fn radio_config() -> Config {
    Config {
        // With a shorter preamble, the chip rejects more good frames.
        preamble_length: PreambleLength::Symbols512,
        sts: Some(StsLength::Units64),
        ..Config::default()
    }
}

/// Lets the responder measure the distance to this board.
pub async fn initiate<S: SpiDevice, I: Wait, D: DelayNs>(
    radio: &mut Dw3110<S, I, D>,
    secret: &Secret,
    own: &Random,
) -> Result<(), Problem> {
    let mut buffer = [0; 125];
    let mut out = [0; 125];

    // Agree on keys.
    out[0] = HELLO;
    out[1..17].copy_from_slice(own);
    radio.set_sts(&SETUP_KEY, 0).await.map_err(problem)?;
    let (_, welcome) = radio
        .transmit_then_receive(&out[..17], Start::Now, &mut buffer, Some(TIMEOUT))
        .await
        .map_err(problem)?;
    let their = welcome.payload.get(1..17).and_then(|b| b.try_into().ok());
    let their = their.ok_or(Problem::WrongSecret)?;
    let keys = Keys::new(secret, own, their);
    keys.verify(WELCOME, &welcome)?;

    // Give the responder time to work out the keys as well.
    Timer::after_millis(5).await;

    // Measure. The nonce can start at zero because the key is new.
    radio.set_sts(&keys.sts, 0).await.map_err(problem)?;
    let poll = keys.sign(POLL, &[], &mut out);
    let (poll_sent, answer) = radio
        .transmit_then_receive(poll, Start::Now, &mut buffer, Some(TIMEOUT))
        .await
        .map_err(problem)?;
    keys.verify(ANSWER, &answer)?;

    let round = answer.received_at.since(poll_sent);
    let wanted = answer.received_at + REPLY_TIME;
    let reply = radio.send_time(wanted).since(answer.received_at);
    let mut times = [0; 16];
    times[..8].copy_from_slice(&round.get().to_le_bytes());
    times[8..].copy_from_slice(&reply.get().to_le_bytes());
    let report = keys.sign(REPORT, &times, &mut out);
    let sent = radio.transmit(report, Start::At(wanted)).await;
    sent.map(|_| ()).map_err(problem)
}

/// Waits for an initiator, and measures the distance to it in metres. Returns
/// `None` if `stop` finishes while it waits.
pub async fn respond<S: SpiDevice, I: Wait, D: DelayNs>(
    radio: &mut Dw3110<S, I, D>,
    secret: &Secret,
    own: &Random,
    stop: impl Future<Output = ()>,
) -> Result<Option<f32>, Problem> {
    let mut buffer = [0; 125];
    let mut out = [0; 125];

    // Agree on keys. Anyone can send a hello, but only a board that knows the
    // secret can go on from there.
    radio.set_sts(&SETUP_KEY, 0).await.map_err(problem)?;
    let hello = radio.receive_until(&mut buffer, Start::Now, stop).await;
    let Some(hello) = hello.map_err(problem)? else {
        return Ok(None);
    };
    let Some((&HELLO, their)) = hello.payload.split_first() else {
        return Err(Problem::WrongSecret);
    };
    let their = their.try_into().map_err(|_| Problem::WrongSecret)?;
    let keys = Keys::new(secret, their, own);
    let welcome = keys.sign(WELCOME, own, &mut out);
    radio.transmit(welcome, Start::Now).await.map_err(problem)?;

    // Measure. The nonce can start at zero because the key is new.
    radio.set_sts(&keys.sts, 0).await.map_err(problem)?;
    let poll = radio.receive(&mut buffer, Start::Now, Some(TIMEOUT)).await;
    let poll = poll.map_err(problem)?;
    keys.verify(POLL, &poll)?;

    let wanted = poll.received_at + REPLY_TIME;
    let reply = radio.send_time(wanted).since(poll.received_at);
    let answer = keys.sign(ANSWER, &[], &mut out);
    let (answer_sent, report) = radio
        .transmit_then_receive(answer, Start::At(wanted), &mut buffer, Some(TIMEOUT))
        .await
        .map_err(problem)?;
    let times = keys.verify(REPORT, &report)?;
    let times: [u8; 16] = times.try_into().map_err(|_| Problem::WrongSecret)?;

    let times = u128::from_le_bytes(times);
    let their_round = Ticks::new(times as u64);
    let their_reply = Ticks::new((times >> 64) as u64);
    let round = report.received_at.since(answer_sent);
    let distance = ranging::double_sided(their_round, reply, round, their_reply);
    Ok(Some(distance))
}

/// Sorts out what can go wrong with a frame. Anything else means that the radio
/// does not work.
fn problem<S: Debug, I: Debug>(error: Error<S, I>) -> Problem {
    match error {
        Error::Timeout => Problem::NoAnswer,
        Error::BadFrame(kind) => Problem::BadFrame(kind),
        Error::StartPassed => Problem::TooLate,
        error => defmt::panic!("the radio failed: {}", defmt::Debug2Format(&error)),
    }
}

/// Keys for a single measurement.
struct Keys {
    sts: [u8; 16],
    mac: [u8; 16],
}

impl Keys {
    /// Both boards add random bytes, so neither can be tricked into using old
    /// keys again.
    fn new(secret: &Secret, initiator: &Random, responder: &Random) -> Self {
        let derive = |label: u8| {
            let mut mac = cmac(secret);
            mac.update(&[label]);
            mac.update(initiator);
            mac.update(responder);
            mac.finalize().into_bytes().into()
        };
        Self {
            sts: derive(1),
            mac: derive(2),
        }
    }

    /// Makes a frame of a kind, a message and a tag that proves where the frame
    /// comes from.
    fn sign<'a>(&self, kind: u8, message: &[u8], buffer: &'a mut [u8]) -> &'a [u8] {
        let signed = 1 + message.len();
        buffer[0] = kind;
        buffer[1..signed].copy_from_slice(message);
        let mut mac = cmac(&self.mac);
        mac.update(&buffer[..signed]);
        buffer[signed..][..TAG].copy_from_slice(&mac.finalize().into_bytes()[..TAG]);
        &buffer[..signed + TAG]
    }

    /// The message in a frame, if the frame is of this kind and its tag is right.
    fn verify<'a>(&self, kind: u8, frame: &Frame<'a>) -> Result<&'a [u8], Problem> {
        let message = || {
            let (signed, tag) = frame.payload.split_last_chunk::<TAG>()?;
            let mut mac = cmac(&self.mac);
            mac.update(signed);
            mac.verify_truncated_left(tag).ok()?;
            let (&k, message) = signed.split_first()?;
            (k == kind).then_some(message)
        };
        message().ok_or(Problem::WrongSecret)
    }
}

fn cmac(key: &[u8; 16]) -> Cmac<Aes128> {
    Cmac::new(key.into())
}
