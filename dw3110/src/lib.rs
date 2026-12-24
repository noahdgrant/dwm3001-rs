#![doc = include_str!("../README.md")]
#![no_std]
#![warn(missing_docs)]

mod address;
mod aes;
mod cir;
mod config;
mod error;
mod listen;
mod pin;
pub mod ranging;
mod regs;
mod signal;
mod time;
mod timeout;

use core::future::{Future, pending};
use core::time::Duration;

use embassy_futures::select::{Either3, select3};
use embedded_hal::spi::Operation;
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::digital::Wait;
use embedded_hal_async::spi::SpiDevice;

pub use address::{Address, BROADCAST, Device, FrameHeader, FrameType, Header};
pub use aes::TagLength;
pub use cir::{Cir, CirPaths, CirSample};
pub use config::{
    AntennaDelay, Channel, Config, DataRate, PreambleCode, PreambleLength, Sfd, StsLength, TxPower,
};
pub use error::{BadFrame, Error};
pub use listen::Listener;
pub use pin::{Pin, PinMode};
use regs::{Command, Reg, aon_cfg, aon_ctrl, clk_ctrl, otp, otp_cfg, seq_ctrl, status, sys_cfg};
use signal::DIAGNOSTICS;
pub use signal::Signal;
pub use time::{Instant, Ticks};
pub use timeout::Timeout;

/// Length of a register address on the bus.
const HEADER: usize = 2;
/// How long the chip gets to start after a reset or a wake-up.
const START_UP_MS: u32 = 20;
/// How long chip select is held low to wake the chip.
const WAKE_UP_NS: u32 = 500_000;
/// More than the chip takes to fall asleep after a frame.
const FALL_ASLEEP_US: u32 = 200;
/// How much longer than twice its time a sleep may take.
const SLEEP_LIMIT_MS: u32 = 1000;
/// More than the longest frame takes to send, which is about 20 ms.
const FRAME_MS: u32 = 100;
/// More than the furthest start time, which is about 8.6 s away.
const LONGEST_WAIT_MS: u32 = 10_000;
/// Qorvo's default antenna delay (DWM3001C datasheet, section 2.3).
const DEFAULT_ANTENNA_DELAY: u16 = 16390;
/// What TX_POWER holds after a reset.
const TX_POWER_RESET: u32 = 0x8282_8282;
/// Crystal trim to use if the chip has none stored.
const DEFAULT_XTAL_TRIM: u8 = 0x2e;
/// DGC_CFG0, which also shows whether the OTP holds receiver settings.
const RX_TUNE: u32 = 0x1000_0240;

/// How long a burst of listening lasts in SNIFF mode. The chip adds one to this
/// number of preamble acquisition chunks. The manual allows 2 as well, but then the
/// chip never recognises an STS, except with the longest chunks.
const SNIFF_ON: u8 = 3;

/// The temperature sensor's resolution, in °C.
const DEGREES_PER_STEP: f32 = 1.05;
/// The supply voltage monitor's resolution, in volts.
const VOLTS_PER_STEP: f32 = 0.0251;
/// 20 °C in steps of the temperature sensor.
const RECALIBRATE_STEPS: u8 = 19;

/// How many samples of the channel impulse response to read at once.
const CIR_CHUNK: usize = 32;

/// The frame types that the filter lets through at first.
const DATA_FRAMES: u16 = 1 << FrameType::Data as u16;

/// The length of an acknowledgement, without its checksum.
const ACK_LENGTH: usize = 3;
/// How many symbols to wait before an acknowledgement, so that the other board can turn
/// its receiver on. The manual wants at least this.
const ACK_DELAY: u8 = 3;
/// How long an acknowledgement may take to start.
const ACK_WAIT: Duration = Duration::from_micros(300);

/// How often to start the PLL again if it does not lock.
const PLL_RETRIES: u8 = 2;

/// When to start sending or receiving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Start {
    /// Right away.
    Now,
    /// At this time, at most 8.6 seconds from now.
    ///
    /// For sending, this is when the end of the start-of-frame delimiter leaves
    /// the antenna. The preamble goes out before it, so leave at least
    /// [`Config::preamble_time`], 30 µs, and the time your code needs. The chip can only start every 8 ns:
    /// see [`Dw3110::send_time`].
    ///
    /// For receiving, this is when the receiver is on.
    At(Instant),
}

/// A received frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Frame<'a> {
    /// The payload, without the checksum.
    pub payload: &'a [u8],
    /// When the frame reached the antenna.
    ///
    /// Once in a while the chip mistakes noise for the start of the signal, and
    /// this is tens of nanoseconds early. The chip does not always notice, so
    /// [filter your distances](crate::ranging).
    pub received_at: Instant,
    /// How the sender's clock compares with ours.
    pub clock_offset: ClockOffset,
    /// How strongly the frame came in.
    pub signal: Signal,
}

/// How much faster the other board's clock runs, in units of 2⁻²⁶.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ClockOffset(i16);

impl ClockOffset {
    /// Makes a clock offset from units of 2⁻²⁶.
    pub const fn from_raw(raw: i16) -> Self {
        Self(raw)
    }

    /// The offset in units of 2⁻²⁶.
    pub const fn raw(self) -> i16 {
        self.0
    }

    /// The offset in parts per million.
    pub fn ppm(self) -> f32 {
        f32::from(self.0) * (1e6 / (1u32 << 26) as f32)
    }

    /// From the 13-bit signed COE_PPM field.
    const fn from_register(value: u16) -> Self {
        Self((value << 3) as i16 >> 3)
    }
}

/// A received frame without data: see [`Dw3110::transmit_sts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct StsFrame {
    /// When the frame reached the antenna, from its scrambled timestamp sequence.
    pub received_at: Instant,
    /// How the sender's clock compares with ours. The STS does not protect this.
    pub clock_offset: ClockOffset,
    /// How strongly the frame came in.
    pub signal: Signal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Uninitialised,
    Asleep,
    /// Awake and doing nothing.
    Idle,
    /// Sending or receiving, or a call was dropped while it did.
    Busy,
}

/// What the module maker measured, with your own values where you gave them.
#[derive(Clone, Copy, Default)]
struct Calibration {
    /// `None` if there is no regulator calibration either.
    bias: Option<u16>,
    xtal: u8,
    pll: Option<u32>,
    has_rx_tune: bool,
    /// What the temperature sensor reads at 22 °C.
    temperature: Option<u8>,
    /// What the supply voltage monitor reads at 3.0 V.
    voltage: Option<u8>,
    channel_5: ChannelCalibration,
    channel_9: ChannelCalibration,
    tx_power: Option<u32>,
    tx_antenna_delay: u16,
    rx_antenna_delay: u16,
}

/// What the module maker measured for one channel.
#[derive(Clone, Copy, Default)]
struct ChannelCalibration {
    tx_power: Option<u32>,
    /// Receive in the high half, transmit in the low half.
    antenna_delay: Option<u32>,
}

impl Calibration {
    /// Picks the values for the channel and the settings.
    fn choose(&mut self, config: &Config) {
        let factory = match config.channel {
            Channel::Ch5 => self.channel_5,
            Channel::Ch9 => self.channel_9,
        };
        self.tx_power = match config.tx_power {
            TxPower::Register(value) => Some(value),
            TxPower::Factory => factory.tx_power,
        };
        (self.tx_antenna_delay, self.rx_antenna_delay) = match config.antenna_delay {
            AntennaDelay::Ticks { tx, rx } => (tx, rx),
            AntennaDelay::Factory => factory
                .antenna_delay
                .map_or((DEFAULT_ANTENNA_DELAY, DEFAULT_ANTENNA_DELAY), |delays| {
                    (delays as u16, (delays >> 16) as u16)
                }),
        };
    }

    fn tx_antenna_delay(&self) -> Ticks {
        Ticks::new(u64::from(self.tx_antenna_delay))
    }
}

/// What a frame consists of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    /// A header and a payload, after the STS if there is one.
    Data,
    /// The same, received into the two buffers in turn.
    DataTwoBuffers,
    /// Nothing after the STS (SP3).
    StsOnly,
}

/// What ended a wait for the interrupt line.
enum Waited {
    Interrupt,
    Expired,
    Stopped,
}

type Result<T, Spi, Irq> = core::result::Result<
    T,
    Error<
        <Spi as embedded_hal::spi::ErrorType>::Error,
        <Irq as embedded_hal::digital::ErrorType>::Error,
    >,
>;

/// The DW3110.
///
/// See the [crate documentation](crate) for an example, and for what happens
/// when you drop a call before it finishes.
pub struct Dw3110<Spi, Irq, Delay> {
    spi: Spi,
    irq: Irq,
    delay: Delay,
    config: Config,
    calibration: Calibration,
    has_sts_key: bool,
    /// Whether frames with data have an STS too, if there is one.
    data_sts: bool,
    sniffs: bool,
    /// What SYS_CFG is set up for.
    format: Format,
    /// What PRE_TOC holds.
    preamble_timeout: u16,
    /// What the temperature sensor read at the last calibration.
    calibrated_at: u8,
    state: State,
    /// The 64-bit address, for the filter.
    long_address: u64,
    /// The frame types that the filter lets through.
    frame_types: u16,
    /// What the filter is set to.
    filter: u16,
    /// Whether to send acknowledgements.
    auto_ack: bool,
    /// Whether to protect the SPI bus with a checksum.
    wants_checksum: bool,
    /// Whether the chip expects it. It does not after a reset.
    sends_checksum: bool,
    /// The checksum of the last read since then.
    last_read: u8,
}

impl<Spi, Irq, Delay> Dw3110<Spi, Irq, Delay>
where
    Spi: SpiDevice,
    Irq: Wait,
    Delay: DelayNs,
{
    /// Makes a driver. Call [`init`](Self::init) before anything else.
    ///
    /// `irq` is the chip's interrupt line, which is active high.
    pub fn new(spi: Spi, irq: Irq, delay: Delay) -> Self {
        Self {
            spi,
            irq,
            delay,
            config: Config::default(),
            calibration: Calibration::default(),
            has_sts_key: false,
            data_sts: true,
            sniffs: false,
            format: Format::Data,
            preamble_timeout: 0,
            calibrated_at: 0,
            state: State::Uninitialised,
            long_address: 0,
            frame_types: DATA_FRAMES,
            filter: DATA_FRAMES,
            auto_ack: false,
            wants_checksum: false,
            sends_checksum: false,
            last_read: 0,
        }
    }

    /// Protects the SPI bus with a checksum, for a long or noisy one. The bus inside a
    /// DWM3001C is short and does not need it.
    ///
    /// Every call then returns [`Error::SpiChecksum`] if something went wrong on the
    /// bus. Without this, the driver cannot tell. The first few transfers after a reset
    /// or [`wake`](Self::wake) are not protected.
    ///
    /// The driver then talks to the chip two or three times as often. At 16 MHz, sending
    /// 5 bytes takes 0.7 ms instead of 0.4 ms, and an answer at a set time needs about
    /// 0.35 ms more. The chip allows at most 20 MHz with this.
    pub fn with_spi_checksum(mut self) -> Self {
        self.wants_checksum = true;
        self
    }

    /// Sets up the chip.
    ///
    /// Reset the chip through its reset line right before this. That is also how
    /// you change the settings later, or recover from an error.
    pub async fn init(&mut self, config: Config) -> Result<(), Spi, Irq> {
        self.state = State::Uninitialised;
        self.config = config;
        self.check_ready().await?;
        self.read_calibration().await?;
        // The chip gets it from its OTP.
        self.long_address = u64::from_le_bytes(self.read(regs::EUI_64).await?);
        self.frame_types = DATA_FRAMES;
        self.auto_ack = false;
        self.data_sts = true;
        self.start_up().await
    }

    /// The trim of the crystal, from 0 to 63. It is zero before [`init`](Self::init).
    pub fn crystal_trim(&self) -> u8 {
        self.calibration.xtal
    }

    /// Changes the trim of the crystal, from 0 to 63, which changes how fast this
    /// board's clock runs. A higher value makes it slower, by about 0.6 ppm for each
    /// step.
    ///
    /// Boards hear each other best when their clocks agree, and
    /// [`ranging::single_sided`] gets more accurate. [`Frame::clock_offset`] is the
    /// difference, and the `match_clocks` example of the `dwm3001c` crate uses it to
    /// find the right trim.
    ///
    /// [`init`](Self::init) goes back to the factory's value. [`wake`](Self::wake) and
    /// [`reconfigure`](Self::reconfigure) keep yours.
    ///
    /// # Panics
    ///
    /// If `trim` is above 63.
    pub async fn set_crystal_trim(&mut self, trim: u8) -> Result<(), Spi, Irq> {
        assert!(trim < 64, "the crystal trim is too high");
        self.idle().await?;
        self.write(regs::XTAL, &[trim]).await?;
        self.calibration.xtal = trim;
        Ok(())
    }

    /// This board's 64-bit address. [`init`](Self::init) reads the one that its maker
    /// stored in the chip. That is 0 if there is none, as on our DWM3001C boards.
    pub fn long_address(&self) -> u64 {
        self.long_address
    }

    /// Changes this board's 64-bit address, until the next [`init`](Self::init).
    ///
    /// With a [`Config::address`], the chip lets frames for either address through.
    /// Without one it does not look at addresses, and this does nothing.
    pub async fn set_long_address(&mut self, address: u64) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.write(regs::EUI_64, &address.to_le_bytes()).await?;
        self.long_address = address;
        Ok(())
    }

    /// Chooses which kinds of frames to receive, until the next [`init`](Self::init). At
    /// first, that is only [`FrameType::Data`].
    ///
    /// This only does something with a [`Config::address`]. Without one, the chip lets
    /// everything through. The chip still checks the network and the address, except of
    /// kinds that have none, such as [`FrameType::Ack`]. Use [`FrameHeader`] to find out
    /// what came in.
    pub async fn set_frame_types(&mut self, types: &[FrameType]) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.frame_types = FrameType::filter(types);
        self.set_filter(self.frame_types).await
    }

    /// Answers data frames and commands that ask for it with an acknowledgement, until
    /// the next [`init`](Self::init). The chip does this by itself, when
    /// [`receive`](Self::receive) or another call receives such a frame. That call then
    /// returns when the acknowledgement is out.
    ///
    /// This only does something with a [`Config::address`]. The other board can use
    /// [`transmit_with_ack`](Self::transmit_with_ack). The chip never acknowledges a
    /// broadcast.
    ///
    /// The chip also acknowledges frames that this driver then drops, with
    /// [`Error::BufferTooSmall`] or [`BadFrame::Timestamp`]. It acknowledges none for a
    /// [`Listener`].
    pub async fn set_auto_ack(&mut self, on: bool) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.auto_ack = on;
        self.write_u32(regs::SYS_CFG, self.sys_cfg(self.format))
            .await
    }

    /// Sends a frame and waits for its acknowledgement. Returns when the frame left the
    /// antenna.
    ///
    /// The `payload` must start with a [`FrameHeader`] that has
    /// [`request_ack`](FrameHeader::request_ack) set. The other board needs
    /// [`set_auto_ack`](Self::set_auto_ack) and the same [`Config`].
    ///
    /// If this returns [`Error::NoAck`], you can send the same frame again. The other
    /// board may then get it twice, so give new frames another
    /// [`sequence`](FrameHeader::sequence) number.
    ///
    /// An acknowledgement only has that number in it. Anyone can fake one, so do not
    /// rely on it for security.
    ///
    /// With [`Config::sts`], an acknowledgement has an STS as well. It counts as a frame
    /// for [`set_sts`](Self::set_sts), on both boards.
    pub async fn transmit_with_ack(&mut self, payload: &[u8]) -> Result<Instant, Spi, Irq> {
        let timeout = Duration::from(self.data_config().frame_time(ACK_LENGTH)) + ACK_WAIT;
        let units = self.timeout_units(Some(timeout).into())?;
        self.prepare_transmit(payload).await?;
        self.set_filter(FrameType::filter(&[FrameType::Ack]))
            .await?;
        self.set_rx_timeout(units).await?;
        self.write_u32(regs::SYS_ENABLE, self.config.rx_events())
            .await?;
        self.start(Start::Now, Command::TxThenRx, Command::DelayedTxThenRx)
            .await?;
        match self.wait(Some(2 * FRAME_MS), pending()).await? {
            Waited::Interrupt => {}
            _ => return Err(Error::NoResponse),
        }

        // The time it came in does not matter, so do not check that.
        let events = self.read_u32(regs::SYS_STATUS).await?;
        let length = self.read_u32(regs::RX_FINFO).await? as usize & 0x3ff;
        let ack: [u8; ACK_LENGTH] = self.read(regs::RX_BUFFER).await?;
        let sent_at = self.read_instant(regs::TX_TIME).await?;
        self.idle().await?;
        let good = events & status::RX_GOOD != 0
            && length == ACK_LENGTH + 2
            && FrameHeader::parse(&ack).is_some_and(|(header, _)| {
                header.frame_type == FrameType::Ack && Some(&header.sequence) == payload.get(2)
            });
        if good { Ok(sent_at) } else { Err(Error::NoAck) }
    }

    /// Sets which frame types the filter lets through.
    async fn set_filter(&mut self, types: u16) -> Result<(), Spi, Irq> {
        if self.filter != types {
            self.write_u16(regs::FF_CFG, types).await?;
            self.filter = types;
        }
        Ok(())
    }

    /// Changes the settings, without a reset.
    ///
    /// The chip forgets the key and nonce: call [`set_sts`](Self::set_sts) again if you
    /// use them.
    ///
    /// This is fastest if the channel stays the same. The chip's clock then goes on as
    /// well. With another channel it pauses for a moment, so do not compare
    /// [`Instant`]s from before and after.
    ///
    /// If this fails, reset the chip and call [`init`](Self::init).
    pub async fn reconfigure(&mut self, config: Config) -> Result<(), Spi, Irq> {
        self.idle().await?;
        // The pause may change.
        self.sniff(false).await?;
        // If this fails halfway, only `init` helps.
        self.state = State::Uninitialised;
        let new_channel = config.channel != self.config.channel;
        self.config = config;
        self.calibration.choose(&config);
        self.has_sts_key = false;
        self.format = Format::Data;

        if new_channel {
            self.stop_pll().await?;
        }
        self.load_channel_calibration().await?;
        self.configure_radio().await?;
        if new_channel {
            self.lock_pll().await?;
            self.calibrate_receiver().await?;
            [_, self.calibrated_at] = self.read_sensors().await?;
        }
        self.finish().await
    }

    /// Sets the key and nonce of the scrambled timestamp sequence (STS), for the
    /// next frame and the ones after it. [`Config::sts`] must be on.
    ///
    /// The STS is what makes receive times hard to fake. Both boards generate it
    /// from the key and the nonce, so both need the same ones. A frame with
    /// another STS ends a receive call with [`BadFrame::Sts`].
    ///
    /// The low 32 bits of the nonce are a counter. The chip counts up by half the
    /// [`StsLength`] for every frame that it sends or receives, so two boards that
    /// take turns stay in step. Frames that it ignores because of
    /// [`Config::address`] count too. After an error the boards may not be in step:
    /// set the key and nonce again on both.
    ///
    /// **Never use a nonce twice with the same key**, also not after a reset.
    /// Someone who recorded the first frame could send it again. The counter uses
    /// up nonces too. An easy way is to agree on a new random key for every
    /// measurement, as the `secure_ranging` examples of the `dwm3001c` crate do.
    ///
    /// The chip forgets the key and nonce when it sleeps.
    pub async fn set_sts(&mut self, key: &[u8; 16], nonce: u128) -> Result<(), Spi, Irq> {
        self.idle().await?;
        if self.config.sts.is_none() {
            return Err(Error::StsOff);
        }
        // The chip wants the last byte of the key first (section 5.8.4.3).
        let key = u128::from_be_bytes(*key).to_le_bytes();
        self.write(regs::STS_KEY, &key).await?;
        self.write(regs::STS_IV, &nonce.to_le_bytes()).await?;
        self.write(regs::STS_CTRL, &[regs::STS_CTRL_LOAD_IV])
            .await?;
        self.has_sts_key = true;
        Ok(())
    }

    /// Chooses whether frames with data carry a scrambled timestamp sequence (STS), until
    /// the next [`init`](Self::init). At first they do, if [`Config::sts`] is on. If that
    /// is off, this does nothing.
    ///
    /// Without it, only [`transmit_sts`](Self::transmit_sts) and
    /// [`receive_sts`](Self::receive_sts) use the STS. Data frames are then as if
    /// [`Config::sts`] was off: they need no key, do not count for the nonce, and nothing
    /// protects their receive times. The other board has to do the same.
    ///
    /// Protocols that measure with frames that are only an STS often send their data this
    /// way. With this, they can mix both kinds without a call to
    /// [`reconfigure`](Self::reconfigure) in between. The 802.15.4z standard calls such
    /// data frames STS packet configuration 0 (SP0).
    pub async fn set_data_sts(&mut self, on: bool) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.data_sts = on;
        self.write_u32(regs::SYS_CFG, self.sys_cfg(self.format))
            .await
    }

    /// Sends a frame, and returns when it left the antenna.
    pub async fn transmit(&mut self, payload: &[u8], start: Start) -> Result<Instant, Spi, Irq> {
        self.prepare_transmit(payload).await?;
        self.finish_transmit(start).await
    }

    /// Listens for `listen`, and sends a frame if no other board starts one in that time.
    /// Otherwise this returns [`Error::ChannelBusy`]. Wait a random time before you try
    /// again, or two boards that wait for a third will both send right after it.
    ///
    /// The chip only notices the preamble of a frame, and not the rest of it. So this
    /// can still send in the middle of another frame. It also takes extra power for the
    /// receiver. With little traffic, [`transmit`](Self::transmit) and a new try when no
    /// answer comes may do just as well.
    pub async fn transmit_if_clear(
        &mut self,
        payload: &[u8],
        listen: Duration,
    ) -> Result<Instant, Spi, Irq> {
        let units = self.timeout_units(Timeout {
            frame: None,
            start: Some(listen),
        })?;
        self.prepare_transmit(payload).await?;
        self.set_rx_timeout(units).await?;
        // The high part can stay on: only this command raises the event.
        let [a, b, c, d] = status::TX_DONE.to_le_bytes();
        let [e, f] = status::CHANNEL_BUSY.to_le_bytes();
        self.write(regs::SYS_ENABLE, &[a, b, c, d, e, f]).await?;
        self.state = State::Busy;
        self.command(Command::TxIfClear).await?;

        let limit = FRAME_MS + listen.as_millis() as u32;
        match self.wait(Some(limit), pending()).await? {
            Waited::Interrupt => {}
            _ => return Err(Error::NoResponse),
        }
        if self.read_u16(regs::SYS_STATUS_HIGH).await? & status::CHANNEL_BUSY != 0 {
            self.idle().await?;
            return Err(Error::ChannelBusy);
        }
        let sent_at = self.read_instant(regs::TX_TIME).await?;
        self.finish().await?;
        Ok(sent_at)
    }

    /// Sends a frame that ends after its scrambled timestamp sequence (STS), without
    /// a header or a payload. Returns when it left the antenna. The other board needs
    /// [`receive_sts`](Self::receive_sts).
    ///
    /// [`Config::sts`] must be on, and [`set_sts`](Self::set_sts) works the same as
    /// for other frames. You can mix both kinds: this only affects one call.
    ///
    /// These frames are shorter than others, which saves time and power. Nothing in
    /// them says who sent them or which measurement they belong to, so the boards have
    /// to agree on that before. The 802.15.4z standard calls this STS packet
    /// configuration 3 (SP3).
    pub async fn transmit_sts(&mut self, start: Start) -> Result<Instant, Spi, Irq> {
        self.prepare_sts().await?;
        self.sniff(false).await?;
        // For the preamble length. There is nothing to give a length of.
        let control = self.config.tx_fctrl(0);
        self.write_u32(regs::TX_FCTRL, control).await?;
        self.finish_transmit(start).await
    }

    /// Receives a frame from [`transmit_sts`](Self::transmit_sts).
    ///
    /// `start` and `timeout` are like those of [`receive`](Self::receive). A frame
    /// with another STS ends the call with [`BadFrame::Sts`]. So does a frame that is
    /// meant for another board, because [`Config::address`] has no effect here.
    pub async fn receive_sts(
        &mut self,
        start: Start,
        timeout: impl Into<Timeout>,
    ) -> Result<StsFrame, Spi, Irq> {
        let timeout = timeout.into();
        let units = self.timeout_units(timeout)?;
        self.prepare_sts().await?;
        self.sniff(timeout.start.is_none()).await?;
        self.set_rx_timeout(units).await?;
        self.write_u32(regs::SYS_ENABLE, status::RX_STS_ENDED)
            .await?;
        self.start(start, Command::Rx, Command::DelayedRx).await?;

        match self
            .wait(rx_limit_ms(start, timeout.frame), pending())
            .await?
        {
            Waited::Interrupt => {}
            _ => return Err(Error::NoResponse),
        }
        let events = self.read_u32(regs::SYS_STATUS).await?;
        let error = if events & status::RX_DONE != 0 {
            (events & status::TIMESTAMP_DONE == 0).then_some(Error::BadFrame(BadFrame::Timestamp))
        } else if events & (status::RX_TIMEOUT | status::PREAMBLE_TIMEOUT) != 0 {
            Some(Error::Timeout)
        } else {
            Some(Error::BadFrame(BadFrame::NoStart))
        };
        if let Some(error) = error {
            self.idle().await?;
            return Err(error);
        }
        self.finish_arrival().await
    }

    /// Sends the frame that is ready in the chip.
    async fn finish_transmit(&mut self, start: Start) -> Result<Instant, Spi, Irq> {
        self.write_u32(regs::SYS_ENABLE, status::TX_DONE).await?;
        self.start(start, Command::Tx, Command::DelayedTx).await?;

        match self.wait(Some(limit_ms(start)), pending()).await? {
            Waited::Interrupt => {}
            _ => return Err(Error::NoResponse),
        }
        let sent_at = self.read_instant(regs::TX_TIME).await?;
        self.finish().await?;
        Ok(sent_at)
    }

    /// Receives a frame into `buffer`.
    ///
    /// Without a `timeout` this waits for as long as it takes. The timeout counts
    /// from `start`. It is an `Option<Duration>` for the whole frame, of up to 1.07
    /// seconds, or a [`Timeout`], which can also stop when no frame starts.
    ///
    /// A damaged frame ends the call with [`Error::BadFrame`]. In a loop that is
    /// normal: call this again. With [`Config::address`], the chip ignores most
    /// damaged frames.
    pub async fn receive<'a>(
        &mut self,
        buffer: &'a mut [u8],
        start: Start,
        timeout: impl Into<Timeout>,
    ) -> Result<Frame<'a>, Spi, Irq> {
        let timeout = timeout.into();
        self.start_receive(start, timeout).await?;
        self.finish_receive(buffer, rx_limit_ms(start, timeout.frame), pending())
            .await?
            .ok_or(Error::NoResponse)
    }

    /// Like [`receive`](Self::receive) without a timeout, but gives up and
    /// returns `None` when `stop` finishes.
    ///
    /// This is the safe way to stop receiving when something else needs
    /// attention: see [the crate documentation](crate#dropping-a-call).
    pub async fn receive_until<'a>(
        &mut self,
        buffer: &'a mut [u8],
        start: Start,
        stop: impl Future<Output = ()>,
    ) -> Result<Option<Frame<'a>>, Spi, Irq> {
        self.start_receive(start, Timeout::default()).await?;
        self.finish_receive(buffer, None, stop).await
    }

    /// Sends a frame, then receives the answer into `buffer`. The chip switches
    /// over by itself, so this catches answers that come right away.
    ///
    /// Returns when the frame left the antenna, and the answer. The `timeout`
    /// is like that of [`receive`](Self::receive), but counts from the end of the sent
    /// frame.
    pub async fn transmit_then_receive<'a>(
        &mut self,
        payload: &[u8],
        start: Start,
        buffer: &'a mut [u8],
        timeout: impl Into<Timeout>,
    ) -> Result<(Instant, Frame<'a>), Spi, Irq> {
        let timeout = timeout.into();
        let units = self.timeout_units(timeout)?;
        self.prepare_transmit(payload).await?;
        self.set_filter(self.frame_types).await?;
        self.set_rx_timeout(units).await?;
        self.write_u32(regs::SYS_ENABLE, self.config.rx_events())
            .await?;
        self.start(start, Command::TxThenRx, Command::DelayedTxThenRx)
            .await?;

        let answer = self
            .finish_receive(buffer, rx_limit_ms(start, timeout.frame), pending())
            .await?
            .ok_or(Error::NoResponse)?;
        let sent_at = self.read_instant(regs::TX_TIME).await?;
        Ok((sent_at, answer))
    }

    /// The time on the chip's clock, to about 8 ns.
    pub async fn now(&mut self) -> Result<Instant, Spi, Irq> {
        self.idle().await?;
        // Reading latches the time, and any write releases it. Writing zeros to
        // SYS_STATUS changes nothing else.
        self.write(regs::SYS_STATUS, &[0]).await?;
        let time = self.read_u32(regs::SYS_TIME).await?;
        Ok(Instant::from_ticks(u64::from(time) << 8))
    }

    /// When a frame really leaves the antenna if you send it with
    /// [`Start::At`]`(wanted)`. That is up to 8 ns earlier than `wanted`.
    ///
    /// Use it to put the time a frame is sent inside that same frame.
    pub fn send_time(&self, wanted: Instant) -> Instant {
        let start = wanted - self.calibration.tx_antenna_delay();
        Instant::from_ticks(u64::from(start.start_time()) << 8)
            + self.calibration.tx_antenna_delay()
    }

    /// The antenna delay in use, as [`AntennaDelay::Ticks`]. It is zero before
    /// [`init`](Self::init).
    pub fn antenna_delay(&self) -> AntennaDelay {
        AntennaDelay::Ticks {
            tx: self.calibration.tx_antenna_delay,
            rx: self.calibration.rx_antenna_delay,
        }
    }

    /// Puts the chip in its deepest sleep, until [`wake`](Self::wake) or a reset.
    pub async fn sleep(&mut self) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.allow_sleep(aon_cfg::WAKE_ON_SELECT).await?;
        self.fall_asleep().await
    }

    /// Puts the chip to sleep, lets it wake itself after `time`, and then does the same
    /// as [`wake`](Self::wake).
    ///
    /// The chip counts in steps of about 0.2 s, and this rounds to the nearest one. Its
    /// clock for this is only good to about 1%, though this measures it every time.
    /// If you need a better one, use [`sleep`](Self::sleep) and a timer of your processor.
    /// That also takes a little less power in the chip.
    ///
    /// If you drop this, the chip may be asleep or awake. [`wake`](Self::wake) works for
    /// both.
    pub async fn sleep_for(&mut self, time: Duration) -> Result<(), Spi, Irq> {
        self.idle().await?;
        let period = self.measure_slow_clock().await?;
        let steps = sleep_steps(time, period).ok_or(Error::TimeoutTooLong)?;
        let [low, high] = steps.to_le_bytes();
        self.write_aon(regs::AON_SLEEP_TIME, low).await?;
        self.write_aon(regs::AON_SLEEP_TIME + 1, high).await?;
        // The manual wants at least 32 µs before the counter goes on.
        self.delay.delay_us(50).await;
        self.allow_sleep(aon_cfg::WAKE_ON_SELECT | aon_cfg::WAKE_ON_TIMER)
            .await?;
        self.fall_asleep().await?;

        let limit = (time.as_millis() as u32).saturating_mul(2) + SLEEP_LIMIT_MS;
        match self.wait(Some(limit), pending()).await? {
            Waited::Interrupt => {}
            _ => return Err(Error::NoResponse),
        }
        self.check_ready().await?;
        self.start_up().await
    }

    /// Sends a frame, and lets the chip fall asleep as soon as it is out. Use
    /// [`wake`](Self::wake) before you use the chip again.
    ///
    /// This saves the time that the chip stays awake after a [`transmit`](Self::transmit)
    /// until the processor puts it to sleep. The chip forgets when the frame left the
    /// antenna, so this cannot return it.
    ///
    /// If you drop this, or if it fails, reset the chip and call [`init`](Self::init).
    pub async fn transmit_then_sleep(&mut self, payload: &[u8]) -> Result<(), Spi, Irq> {
        self.prepare_transmit(payload).await?;
        // An event would keep the chip awake.
        self.write_u32(regs::SYS_ENABLE, 0).await?;
        self.state = State::Uninitialised;
        self.allow_sleep(aon_cfg::WAKE_ON_SELECT).await?;
        let sequence = self.read_u32(regs::SEQ_CTRL).await?;
        self.write_u32(regs::SEQ_CTRL, sequence | seq_ctrl::SLEEP_AFTER_TX)
            .await?;
        // Nothing may follow this: it could reach a chip that sleeps.
        self.send(&Command::Tx.header()).await?;

        // The chip cannot say that it is asleep.
        let time = Duration::from(self.data_config().frame_time(payload.len()));
        self.delay
            .delay_us(time.as_micros() as u32 + FALL_ASLEEP_US)
            .await;
        self.state = State::Asleep;
        Ok(())
    }

    /// Lets the chip sleep, and sets what wakes it.
    async fn allow_sleep(&mut self, wake_on: u8) -> Result<(), Spi, Irq> {
        // Restore nothing on wake-up: `wake` sets everything up again.
        self.write_u16(regs::AON_DIG_CFG, 0).await?;
        self.write(regs::AON_CFG, &[aon_cfg::SLEEP | wake_on]).await
    }

    /// Copies the settings of `allow_sleep` to the part of the chip that stays awake,
    /// which puts the rest to sleep.
    async fn fall_asleep(&mut self) -> Result<(), Spi, Irq> {
        self.state = State::Asleep;
        self.write(regs::AON_CTRL, &[0]).await?;
        self.write_last(regs::AON_CTRL, &[aon_ctrl::UPLOAD]).await
    }

    /// Measures the clock that runs while the chip sleeps. Returns its period, in
    /// periods of the 38.4 MHz crystal.
    async fn measure_slow_clock(&mut self) -> Result<u16, Spi, Irq> {
        // The manual does not say what the other bits do.
        let control = self.read_aon(regs::AON_CLOCK_CTRL).await? & !regs::AON_CLOCK_CTRL_MEASURE;
        self.write_aon(regs::AON_CLOCK_CTRL, control).await?;
        self.write_aon(regs::AON_CLOCK_CTRL, control | regs::AON_CLOCK_CTRL_MEASURE)
            .await?;
        self.delay.delay_ms(2).await;
        let low = self.read_aon(regs::AON_CLOCK_PERIOD).await?;
        let high = self.read_aon(regs::AON_CLOCK_PERIOD + 1).await?;
        self.write_aon(regs::AON_CLOCK_CTRL, control).await?;
        match u16::from_le_bytes([low, high]) {
            0 => Err(Error::NoResponse),
            period => Ok(period),
        }
    }

    /// Reads the memory that the chip keeps while it sleeps.
    async fn read_aon(&mut self, address: u16) -> Result<u8, Spi, Irq> {
        self.write_u16(regs::AON_ADDR, address).await?;
        self.write(regs::AON_CTRL, &[aon_ctrl::ACCESS]).await?;
        self.write(regs::AON_CTRL, &[aon_ctrl::ACCESS | aon_ctrl::READ])
            .await?;
        let [data] = self.read(regs::AON_RDATA).await?;
        self.write(regs::AON_CTRL, &[0]).await?;
        Ok(data)
    }

    /// Writes the memory that the chip keeps while it sleeps, from address 0x100 on.
    async fn write_aon(&mut self, address: u16, data: u8) -> Result<(), Spi, Irq> {
        self.write(regs::AON_WDATA, &[data]).await?;
        self.write_u16(regs::AON_ADDR, address).await?;
        // The manual writes these bits one after the other, which has no effect.
        self.write(regs::AON_CTRL, &[aon_ctrl::ACCESS | aon_ctrl::WRITE_HIGH])
            .await?;
        self.write(regs::AON_CTRL, &[0]).await
    }

    /// Wakes the chip and sets it up again. This also calibrates it: see
    /// [`recalibrate`](Self::recalibrate).
    ///
    /// Does nothing if the chip is awake. The chip's clock starts again from
    /// zero, so older [`Instant`]s mean nothing after this.
    pub async fn wake(&mut self) -> Result<(), Spi, Irq> {
        match self.state {
            State::Uninitialised => return Err(Error::NotRunning),
            State::Idle | State::Busy => return Ok(()),
            State::Asleep => {}
        }
        // A chip that is still falling asleep does not notice chip select. In a test,
        // 20 µs was enough.
        self.delay.delay_us(100).await;
        self.spi
            .transaction(&mut [Operation::DelayNs(WAKE_UP_NS)])
            .await
            .map_err(Error::Spi)?;
        self.check_ready().await?;
        self.start_up().await
    }

    /// The temperature inside the chip in °C, to about 1 °C. The reference that the
    /// chip maker stored is only good to 2 °C. `None` means that there is none.
    pub async fn temperature(&mut self) -> Result<Option<f32>, Spi, Irq> {
        self.idle().await?;
        let [_, reading] = self.read_sensors().await?;
        let reference = self.calibration.temperature;
        Ok(
            reference
                .map(|at_22| (f32::from(reading) - f32::from(at_22)) * DEGREES_PER_STEP + 22.0),
        )
    }

    /// The chip's supply voltage, which it can measure from 2.25 V to 3.76 V in steps
    /// of 25 mV. `None` means that the chip maker stored no reference for it.
    ///
    /// The chip measures it while it is idle. Sending a frame takes more current, so
    /// a battery that is almost empty may give less then.
    pub async fn supply_voltage(&mut self) -> Result<Option<f32>, Spi, Irq> {
        self.idle().await?;
        let [reading, _] = self.read_sensors().await?;
        let reference = self.calibration.voltage;
        Ok(reference.map(|at_3| (f32::from(reading) - f32::from(at_3)) * VOLTS_PER_STEP + 3.0))
    }

    /// Calibrates the chip again if its temperature changed by 20 °C since the last
    /// time, which it needs to keep working well. Returns whether it did.
    ///
    /// Call this now and then if the chip stays awake for long.
    /// [`init`](Self::init) and [`wake`](Self::wake) always calibrate.
    ///
    /// The chip keeps its settings and the STS key. On channel 9 its clock pauses
    /// for about 0.4 ms, so do not compare [`Instant`]s from before and after.
    pub async fn recalibrate(&mut self) -> Result<bool, Spi, Irq> {
        self.idle().await?;
        let [_, now] = self.read_sensors().await?;
        if now.abs_diff(self.calibrated_at) < RECALIBRATE_STEPS {
            return Ok(false);
        }
        // If this fails halfway, only `init` helps.
        self.state = State::Uninitialised;
        // On channel 5 the PLL does not need it (section 10.4).
        if self.config.channel == Channel::Ch9 {
            self.stop_pll().await?;
            self.lock_pll().await?;
        }
        self.calibrate_receiver().await?;
        self.finish().await?;
        self.calibrated_at = now;
        Ok(true)
    }

    /// Reads samples of the channel impulse response (CIR) of the last received frame,
    /// from sample number `start` on.
    ///
    /// The CIR shows how strongly the signal came in over time: first directly, then
    /// from every reflection. Together with [`cir_paths`](Self::cir_paths) it can
    /// tell you whether something blocks the direct way. Ranging does not need it.
    ///
    /// Call this before you send or receive again. It also works after a
    /// [`BadFrame::Sts`]. Without a frame, the samples mean nothing.
    ///
    /// # Panics
    ///
    /// If there are fewer than `start + samples.len()` samples: see [`Cir::len`].
    pub async fn read_cir(
        &mut self,
        cir: Cir,
        start: usize,
        samples: &mut [CirSample],
    ) -> Result<(), Spi, Irq> {
        let mut place = cir.place(start..start + samples.len());
        self.check_cir(cir).await?;
        self.write_u16(regs::CLK_CTRL, clk_ctrl::READ_CIR).await?;
        self.write(regs::PTR_ADDR_A, &[regs::ACC_MEM]).await?;
        // The chip sends a byte that means nothing before the samples.
        let mut bytes = [0; 1 + CIR_CHUNK * CirSample::BYTES];
        for chunk in samples.chunks_mut(CIR_CHUNK) {
            self.write_u16(regs::PTR_OFFSET_A, place).await?;
            let bytes = &mut bytes[..1 + chunk.len() * CirSample::BYTES];
            self.read_into(regs::INDIRECT_PTR_A, bytes).await?;
            for (sample, bytes) in chunk
                .iter_mut()
                .zip(bytes[1..].chunks_exact(CirSample::BYTES))
            {
                *sample = CirSample::from_bytes(bytes);
            }
            place += chunk.len() as u16;
        }
        self.write_u16(regs::CLK_CTRL, clk_ctrl::AUTOMATIC).await
    }

    /// Where the chip found the first path and the strongest one in the channel
    /// impulse response of the last received frame. Call this before you send or
    /// receive again.
    pub async fn cir_paths(&mut self, cir: Cir) -> Result<CirPaths, Spi, Irq> {
        self.check_cir(cir).await?;
        let (peak, first) = match cir {
            Cir::Preamble => (regs::IP_DIAG_0, regs::IP_DIAG_8),
            Cir::Sts => (regs::STS_DIAG_0, regs::STS_DIAG_8),
        };
        let peak = self.read_u32(peak).await?;
        let first = self.read_u32(first).await?;
        Ok(CirPaths::new(cir, peak, first))
    }

    async fn check_cir(&mut self, cir: Cir) -> Result<(), Spi, Irq> {
        self.idle().await?;
        if cir == Cir::Sts && self.sts(self.format).is_none() {
            return Err(Error::StsOff);
        }
        Ok(())
    }

    /// Sends the same frame again and again, for tests of the transmitter in a lab.
    /// `interval` is from the start of one frame to the start of the next. If the frame
    /// takes longer than that, there is only a short pause in between.
    ///
    /// This goes on until you reset the chip, without the processor. Every other call
    /// returns [`Error::NotRunning`] until then: reset the chip through its reset line
    /// and call [`init`](Self::init).
    ///
    /// With [`Config::sts`], call [`set_sts`](Self::set_sts) first.
    ///
    /// **Only use this in a shielded lab.** Regulations limit how much a UWB device may
    /// send, and this can go far beyond that.
    pub async fn repeat_frame(&mut self, payload: &[u8], interval: Ticks) -> Result<(), Spi, Irq> {
        self.prepare_transmit(payload).await?;
        // If this fails halfway, only a reset helps.
        self.state = State::Uninitialised;
        self.force_transmitter().await?;
        let test = self.read_u32(regs::TEST_CTRL).await?;
        self.write_u32(regs::TEST_CTRL, test | regs::TEST_CTRL_REPEAT)
            .await?;
        // In steps of 256 ticks. We measured that the chip adds two of them. It also
        // needs a value of at least two.
        let interval = (interval.get() / 256)
            .saturating_sub(2)
            .clamp(2, u64::from(u32::MAX));
        self.write_u32(regs::DX_TIME, interval as u32).await?;
        self.command(Command::Tx).await
    }

    /// Sends an unmodulated carrier, to measure the frequency in a lab.
    ///
    /// Like [`repeat_frame`](Self::repeat_frame), this goes on until you reset the chip.
    ///
    /// **Only use this in a shielded lab.** All the power is at a single frequency, which
    /// regulations do not allow.
    pub async fn transmit_carrier(&mut self) -> Result<(), Spi, Irq> {
        self.idle().await?;
        // If this fails halfway, only a reset helps.
        self.state = State::Uninitialised;
        let regulators = self.read_u32(regs::LDO_CTRL).await?;
        self.write_u32(regs::LDO_CTRL, regulators | regs::LDO_CTRL_TRANSMIT)
            .await?;
        self.force_transmitter().await?;
        self.write_u32(regs::TX_SEQUENCE, regs::TX_SEQUENCE_OFF)
            .await?;
        self.write(regs::TX_TEST, &[regs::TX_TEST_CARRIER]).await?;
        self.write_u16(regs::PG_TEST, regs::PG_TEST_CARRIER).await
    }

    /// Keeps the transmitter on, also between frames.
    async fn force_transmitter(&mut self) -> Result<(), Spi, Irq> {
        let blocks = self.config.channel.transmitter_blocks();
        self.write_u32(regs::RF_ENABLE, blocks).await?;
        self.write_u32(regs::RF_SWITCH, regs::RF_SWITCH_TRANSMIT)
            .await?;
        self.write_u32(regs::RF_CTRL_MASK, blocks).await?;
        self.write_u16(regs::CLK_CTRL, clk_ctrl::TRANSMIT).await
    }

    /// Sets what one of the chip's GPIO pins does.
    ///
    /// The chip forgets this when it sleeps or resets.
    pub async fn set_pin(&mut self, pin: Pin, mode: PinMode) -> Result<(), Spi, Irq> {
        self.idle().await?;
        // Without its clock, the chip ignores the other registers.
        self.write(regs::CLK_CTRL_HIGH, &[regs::CLK_CTRL_HIGH_GPIO])
            .await?;
        let bit = 1 << pin as u8;
        let set = |old: u16, on| if on { old | bit } else { old & !bit };

        // An output gets its level first, so that it does not show the old one.
        if let PinMode::Low | PinMode::High = mode {
            let levels = self.read_u16(regs::GPIO_OUT).await?;
            self.write_u16(regs::GPIO_OUT, set(levels, mode == PinMode::High))
                .await?;
        }
        if mode == PinMode::Signal {
            self.write_u16(regs::LED_CTRL, regs::LED_CTRL_BLINK).await?;
        }
        let shift = 3 * pin as u32;
        let modes = self.read_u32(regs::GPIO_MODE).await? & !(0b111 << shift);
        let directions = self.read_u16(regs::GPIO_DIR).await?;
        self.write_u16(regs::GPIO_DIR, set(directions, mode == PinMode::Input))
            .await?;
        self.write_u32(
            regs::GPIO_MODE,
            modes | u32::from(mode == PinMode::Signal) << shift,
        )
        .await
    }

    /// Whether one of the chip's GPIO pins is high. This also works for outputs.
    pub async fn pin_is_high(&mut self, pin: Pin) -> Result<bool, Spi, Irq> {
        self.idle().await?;
        self.write(regs::CLK_CTRL_HIGH, &[regs::CLK_CTRL_HIGH_GPIO])
            .await?;
        Ok(self.read_u16(regs::GPIO_RAW).await? & 1 << pin as u8 != 0)
    }

    /// Reads a register, for things that this driver does not support. `file` and
    /// `offset` are as in chapter 8 of the DW3000 User Manual: 0x07:48 is file 0x07
    /// and offset 0x48. The lowest byte comes first.
    ///
    /// This can also read what the chip measured for the last frame, as long as you
    /// call it before you send or receive again.
    ///
    /// # Panics
    ///
    /// If `file` is above 0x1f or `offset` above 0x7f. The manual says how to reach
    /// further into a long register file, through its registers 1F:04 and 1F:08.
    pub async fn read_register(
        &mut self,
        file: u8,
        offset: u8,
        data: &mut [u8],
    ) -> Result<(), Spi, Irq> {
        let reg = Reg::checked(file, offset);
        self.idle().await?;
        self.read_into(reg, data).await
    }

    /// Writes a register: see [`read_register`](Self::read_register).
    ///
    /// The driver does not know about the change. It may write the same register
    /// later, or rely on what it wrote before, so other calls can stop working.
    /// [`init`](Self::init) and [`wake`](Self::wake) set the chip up again: repeat
    /// your changes after them.
    ///
    /// # Panics
    ///
    /// Like [`read_register`](Self::read_register).
    pub async fn write_register(
        &mut self,
        file: u8,
        offset: u8,
        data: &[u8],
    ) -> Result<(), Spi, Irq> {
        let reg = Reg::checked(file, offset);
        self.idle().await?;
        self.write_from(reg, data).await
    }

    /// Reads the supply voltage monitor and the temperature sensor.
    async fn read_sensors(&mut self) -> Result<[u8; 2], Spi, Irq> {
        self.write(regs::SAR_TEST, &[regs::SAR_TEST_TEMPERATURE])
            .await?;
        self.write(regs::SAR_CTRL, &[1]).await?;
        let mut done = false;
        for _ in 0..20 {
            self.delay.delay_us(10).await;
            if self.read::<1>(regs::SAR_STATUS).await?[0] & 1 != 0 {
                done = true;
                break;
            }
        }
        let readings = self.read(regs::SAR_READING).await?;
        self.write(regs::SAR_CTRL, &[0]).await?;
        self.write(regs::SAR_TEST, &[0]).await?;
        if done {
            Ok(readings)
        } else {
            Err(Error::NoResponse)
        }
    }

    /// Takes the chip from IDLE_PLL to IDLE_RC.
    async fn stop_pll(&mut self) -> Result<(), Spi, Irq> {
        self.write_u16(regs::CLK_CTRL, clk_ctrl::FAST_RC).await?;
        let sequence = self.read_u32(regs::SEQ_CTRL).await? & !seq_ctrl::START_PLL;
        self.write_u32(regs::SEQ_CTRL, sequence | seq_ctrl::STOP_PLL)
            .await?;
        self.write_u32(regs::SEQ_CTRL, sequence).await
    }

    /// Waits until the chip has started, and checks that it did.
    async fn check_ready(&mut self) -> Result<(), Spi, Irq> {
        self.sends_checksum = false;
        // The chip raises its interrupt line when it is ready for SPI.
        match self.wait(Some(START_UP_MS), pending()).await? {
            Waited::Interrupt => {}
            _ => return Err(Error::NotReady),
        }
        let id = self.read_u32(regs::DEV_ID).await?;
        // 0xDECA0302, with 1 instead of 0 for the version with two antennas.
        if id & !0x10 != 0xdeca_0302 {
            return Err(Error::WrongDevice(id));
        }
        // Anything else that raises the line means that the chip was not reset.
        if self.read_u32(regs::SYS_STATUS).await? & status::SPI_READY == 0 {
            return Err(Error::NotReady);
        }
        if self.wants_checksum {
            self.write_u32(regs::SYS_CFG, sys_cfg::SPI_CHECKSUM).await?;
            self.sends_checksum = true;
            self.last_read = 0;
        }
        Ok(())
    }

    /// Takes the chip from just started to ready.
    async fn start_up(&mut self) -> Result<(), Spi, Irq> {
        self.has_sts_key = false;
        self.sniffs = false;
        self.format = Format::Data;
        self.preamble_timeout = 0;
        self.load_calibration().await?;
        self.load_channel_calibration().await?;
        self.configure_radio().await?;
        self.lock_pll().await?;
        self.calibrate_receiver().await?;
        [_, self.calibrated_at] = self.read_sensors().await?;

        self.write(regs::SYS_ENABLE, &[0; 6]).await?;
        self.finish().await
    }

    /// Reads the factory calibration from the OTP. This takes a while, so the
    /// driver remembers it for when the chip wakes up.
    async fn read_calibration(&mut self) -> Result<(), Spi, Irq> {
        let ldo_low = self.read_otp(otp::LDO_TUNE_LOW).await?;
        let ldo_high = self.read_otp(otp::LDO_TUNE_HIGH).await?;
        let bias = (self.read_otp(otp::BIAS_TUNE).await? >> 16) as u16 & 0x1f;
        let xtal = self.read_otp(otp::XTAL_TRIM).await? as u8 & 0x3f;
        let pll = self.read_otp(otp::PLL_LOCK_CODE).await?;
        let rx_tune = self.read_otp(otp::RX_TUNE).await?;
        let temperature = self.read_otp(otp::TEMPERATURE).await? as u8;
        let voltage = (self.read_otp(otp::VOLTAGE).await? >> 16) as u8;
        let channel_5 = self.read_channel_calibration(Channel::Ch5).await?;
        let channel_9 = self.read_channel_calibration(Channel::Ch9).await?;

        self.calibration = Calibration {
            bias: (ldo_low != 0 && ldo_high != 0 && bias != 0).then_some(bias),
            xtal: if xtal == 0 { DEFAULT_XTAL_TRIM } else { xtal },
            pll: (pll != 0).then_some(pll),
            has_rx_tune: rx_tune == RX_TUNE,
            temperature: (temperature != 0).then_some(temperature),
            voltage: (voltage != 0).then_some(voltage),
            channel_5,
            channel_9,
            ..Calibration::default()
        };
        self.calibration.choose(&self.config);
        Ok(())
    }

    async fn read_channel_calibration(
        &mut self,
        channel: Channel,
    ) -> Result<ChannelCalibration, Spi, Irq> {
        let tx_power = self.read_otp(channel.tx_power_address()).await?;
        let antenna_delay = self.read_otp(channel.antenna_delay_address()).await?;
        Ok(ChannelCalibration {
            tx_power: programmed(tx_power),
            antenna_delay: programmed(antenna_delay),
        })
    }

    /// Copies the calibration that does not depend on the settings to the registers.
    async fn load_calibration(&mut self) -> Result<(), Spi, Irq> {
        let calibration = self.calibration;

        if let Some(bias) = calibration.bias {
            self.write_u16(regs::OTP_CFG, otp_cfg::LOAD_LDO | otp_cfg::LOAD_BIAS)
                .await?;
            let reserved = self.read_u16(regs::BIAS_CTRL).await? & !0x1f;
            self.write_u16(regs::BIAS_CTRL, reserved | bias).await?;
        }
        self.write(regs::XTAL, &[calibration.xtal]).await?;
        if let Some(pll) = calibration.pll {
            self.write_u32(regs::PLL_CC, pll).await?;
        }
        Ok(())
    }

    /// Copies the calibration for the current settings to the registers.
    async fn load_channel_calibration(&mut self) -> Result<(), Spi, Irq> {
        let calibration = self.calibration;
        let channel = self.config.channel;

        if calibration.has_rx_tune {
            let channel_9 = match channel {
                Channel::Ch5 => 0,
                Channel::Ch9 => otp_cfg::CHANNEL_9,
            };
            self.write_u16(regs::OTP_CFG, otp_cfg::LOAD_RX_TUNING | channel_9)
                .await?;
        } else {
            self.write_u32(regs::DGC_CFG0, RX_TUNE).await?;
            self.write_u32(regs::DGC_CFG1, 0x1b6d_a489).await?;
            let Reg(file, offset) = regs::DGC_LUT;
            for (i, value) in (0u8..).zip(channel.gain_table()) {
                self.write_u32(Reg(file, offset + 4 * i), value).await?;
            }
        }

        // `reconfigure` may have to undo another value.
        let tx_power = calibration.tx_power.unwrap_or(TX_POWER_RESET);
        self.write_u32(regs::TX_POWER, tx_power).await?;
        self.write_u16(regs::TX_ANTD, calibration.tx_antenna_delay)
            .await?;
        self.write_u16(regs::RX_ANTD, calibration.rx_antenna_delay)
            .await?;
        // Have the chip keep its measurements of each signal.
        let cia_conf = self.read_u32(regs::RX_ANTD).await?;
        self.write_u32(regs::RX_ANTD, cia_conf & !regs::CIA_CONF_MINIMAL)
            .await
    }

    async fn configure_radio(&mut self) -> Result<(), Spi, Irq> {
        let config = self.config;
        if let Some(address) = config.address {
            // Before SYS_CFG, which turns the filter on.
            self.write_u32(regs::PANADR, address.register()).await?;
            self.write(regs::EUI_64, &self.long_address.to_le_bytes())
                .await?;
            self.write_u16(regs::FF_CFG, self.frame_types).await?;
            self.filter = self.frame_types;
            self.write(regs::ACK_TIM, &[ACK_DELAY]).await?;
            // The chip takes the preamble length of its acknowledgements from here.
            self.write_u32(regs::TX_FCTRL, config.tx_fctrl(0)).await?;
        }
        self.write_u32(regs::SYS_CFG, self.sys_cfg(Format::Data))
            .await?;
        self.write_u16(regs::CHAN_CTRL, config.chan_ctrl()).await?;
        if let Some(length) = config.sts {
            self.write(regs::STS_LENGTH, &[length.code()]).await?;
            self.write(regs::STS_MINIMUM_THRESHOLD, &[length.minimum_threshold()])
                .await?;
            // The manual recommends this value (section 8.2.13.40).
            self.write(regs::STS_TUNING, &[0x9b]).await?;
            self.write(regs::STS_CHECKS, &[regs::STS_CHECKS_ON]).await?;
        }

        // Receiver settings for this preamble length.
        let parameters = if config.long_preamble() {
            otp_cfg::LOAD_RX_PARAMETERS
        } else {
            otp_cfg::LOAD_RX_PARAMETERS | otp_cfg::SHORT_PREAMBLE
        };
        self.write_u16(regs::OTP_CFG, parameters).await?;
        // PAC in bits 1:0. The manual asks to clear bit 4.
        let dtune0 = self.read_u16(regs::DTUNE0).await? & !0b1_0011;
        self.write_u16(regs::DTUNE0, dtune0 | config.pac_code())
            .await?;
        self.write_u16(regs::RX_SFD_TOC, config.sfd_timeout())
            .await?;
        self.write_u32(regs::DTUNE3, 0xaf5f_35cc).await?;
        // How many symbols to receive before looking for the SFD. The manual
        // calls this register reserved; the values are the ones that Qorvo's and
        // other drivers use.
        let hold_off = match config.preamble_length {
            PreambleLength::Symbols64 => 0x14,
            _ => 0x20,
        };
        self.write(regs::DTUNE4_SFD_HOLD_OFF, &[hold_off]).await?;
        // Threshold 0x32 in bits 14:9, and the enable bit.
        let dgc = self.read_u16(regs::DGC_CFG).await? & !(0x3f << 9);
        self.write_u16(regs::DGC_CFG, dgc | 0x32 << 9 | 1).await?;

        self.write(regs::RF_TX_CTRL_1, &[0x0e]).await?;
        self.write_u32(regs::RF_TX_CTRL_2, config.channel.rf_tx_ctrl_2())
            .await?;
        self.write(regs::LDO_RLOAD, &[0x14]).await
    }

    /// Starts the PLL, which takes the chip from IDLE_RC to IDLE_PLL.
    async fn lock_pll(&mut self) -> Result<(), Spi, Irq> {
        let channel = self.config.channel;
        self.write_u16(regs::PLL_CFG, channel.pll_cfg()).await?;
        if self.try_lock_pll().await? {
            return Ok(());
        }
        // According to Qorvo, some chips need other settings at -30 °C and below.
        self.write(regs::PLL_CAL_HIGH, &[regs::PLL_CAL_WATCHDOG])
            .await?;
        self.write_u16(regs::PLL_CFG, channel.pll_cfg_retry())
            .await?;
        for _ in 0..PLL_RETRIES {
            self.stop_pll().await?;
            if self.try_lock_pll().await? {
                return Ok(());
            }
        }
        Err(Error::PllUnlocked)
    }

    /// Starts the PLL once, and returns whether it locked.
    async fn try_lock_pll(&mut self) -> Result<bool, Spi, Irq> {
        self.write_u32(regs::SYS_STATUS, status::PLL_LOCKED).await?;
        self.write_u16(regs::CLK_CTRL, clk_ctrl::AUTOMATIC).await?;
        // Calibrate (bit 8), with the lock delay that the manual recommends.
        self.write_u16(regs::PLL_CAL, 1 << 8 | 0x81).await?;
        let sequence = self.read_u32(regs::SEQ_CTRL).await?;
        self.write_u32(regs::SEQ_CTRL, sequence | seq_ctrl::START_PLL)
            .await?;

        for _ in 0..20 {
            self.delay.delay_us(50).await;
            if self.read_u32(regs::SYS_STATUS).await? & status::PLL_LOCKED != 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Calibrates the receiver (section 8.2.5.2). It needs three regulators that
    /// are otherwise off while the chip is idle.
    async fn calibrate_receiver(&mut self) -> Result<(), Spi, Irq> {
        const REGULATORS: u16 = 0x0105;
        const DELAY: u32 = 2 << 16;
        const FAILED: u32 = 0x1fff_ffff;

        let ldo_ctrl = self.read_u16(regs::LDO_CTRL).await?;
        self.write_u16(regs::LDO_CTRL, ldo_ctrl | REGULATORS)
            .await?;
        self.delay.delay_us(20).await;

        // Calibration mode in bits 1:0, start in bit 4.
        self.write_u32(regs::RX_CAL, DELAY | 1).await?;
        self.write_u32(regs::RX_CAL, DELAY | 1 | 1 << 4).await?;
        let mut done = false;
        for _ in 0..20 {
            self.delay.delay_us(50).await;
            if self.read::<1>(regs::RX_CAL_STS).await?[0] & 1 != 0 {
                done = true;
                break;
            }
        }
        // Back to normal mode. Bit 16 makes the results readable.
        self.write_u32(regs::RX_CAL, DELAY | 1 << 16).await?;
        self.write(regs::RX_CAL_STS, &[1]).await?;
        let i = self.read_u32(regs::RX_CAL_RESI).await?;
        let q = self.read_u32(regs::RX_CAL_RESQ).await?;
        self.write_u16(regs::LDO_CTRL, ldo_ctrl).await?;

        if !done || i == FAILED || q == FAILED {
            return Err(Error::CalibrationFailed);
        }
        Ok(())
    }

    async fn prepare_transmit(&mut self, payload: &[u8]) -> Result<(), Spi, Irq> {
        if payload.len() > self.config.max_payload() {
            return Err(Error::PayloadTooLong);
        }
        self.prepare().await?;
        self.set_format(Format::Data).await?;
        self.sniff(false).await?;
        self.write_from(regs::TX_BUFFER, payload).await?;
        // The chip adds the two checksum bytes.
        let control = self.config.tx_fctrl(payload.len() as u16 + 2);
        self.write_u32(regs::TX_FCTRL, control).await
    }

    async fn start_receive(&mut self, start: Start, timeout: Timeout) -> Result<(), Spi, Irq> {
        let units = self.timeout_units(timeout)?;
        self.prepare().await?;
        self.set_format(Format::Data).await?;
        // The preamble timeout does not count the pauses.
        self.sniff(timeout.start.is_none()).await?;
        self.set_filter(self.frame_types).await?;
        self.set_rx_timeout(units).await?;
        self.write_u32(regs::SYS_ENABLE, self.config.rx_events())
            .await?;
        self.start(start, Command::Rx, Command::DelayedRx).await
    }

    /// The settings for frames with data.
    fn data_config(&self) -> Config {
        Config {
            sts: self.sts(Format::Data),
            ..self.config
        }
    }

    /// The STS of frames with this format.
    fn sts(&self, format: Format) -> Option<StsLength> {
        let has_sts = self.data_sts || format == Format::StsOnly;
        self.config.sts.filter(|_| has_sts)
    }

    /// SYS_CFG for a format, without a receive timeout.
    fn sys_cfg(&self, format: Format) -> u32 {
        let value = match format {
            Format::Data => self.data_config().sys_cfg(),
            // The chip would not listen again by itself: see `Listener`.
            Format::DataTwoBuffers => {
                self.data_config().sys_cfg()
                    & !(sys_cfg::DISABLE_DOUBLE_BUFFER | sys_cfg::KEEP_LISTENING)
            }
            Format::StsOnly => self.config.sys_cfg_sts_only(),
        };
        // With two buffers, the receiver goes on again before an acknowledgement is out.
        let auto_ack = self.auto_ack && format != Format::DataTwoBuffers;
        value
            | if self.wants_checksum {
                sys_cfg::SPI_CHECKSUM
            } else {
                0
            }
            | if auto_ack { sys_cfg::AUTO_ACK } else { 0 }
    }

    async fn set_format(&mut self, format: Format) -> Result<(), Spi, Irq> {
        if self.format != format {
            self.write_u32(regs::SYS_CFG, self.sys_cfg(format)).await?;
            self.format = format;
        }
        Ok(())
    }

    /// Turns SNIFF mode on, if the settings ask for it, or off. It has to be off to
    /// send: otherwise the chip sometimes sends a wrong STS.
    async fn sniff(&mut self, on: bool) -> Result<(), Spi, Irq> {
        let pause = self.config.sniff_off_micros;
        if pause != 0 && self.sniffs != on {
            let value = if on { [SNIFF_ON, pause] } else { [0, 0] };
            self.write(regs::RX_SNIFF, &value).await?;
            self.sniffs = on;
        }
        Ok(())
    }

    /// The timeouts in the chip's units: for the frame, and for its preamble. Zero
    /// means none.
    fn timeout_units(&self, timeout: Timeout) -> Result<(u32, u16), Spi, Irq> {
        let frame = timeout_units(timeout.frame).ok_or(Error::TimeoutTooLong)?;
        let start = match timeout.start {
            Some(time) => self
                .config
                .preamble_timeout(time)
                .ok_or(Error::TimeoutTooLong)?,
            None => 0,
        };
        Ok((frame, start))
    }

    /// Sets the receive timeouts. Zero turns them off.
    async fn set_rx_timeout(&mut self, (units, preamble): (u32, u16)) -> Result<(), Spi, Irq> {
        if preamble != self.preamble_timeout {
            self.write_u16(regs::PRE_TOC, preamble).await?;
            self.preamble_timeout = preamble;
        }
        let mut config = self.sys_cfg(self.format);
        if units != 0 {
            let [a, b, c, _] = units.to_le_bytes();
            self.write(regs::RX_FWTO, &[a, b, c]).await?;
            config |= sys_cfg::RX_TIMEOUT;
        }
        self.write_u32(regs::SYS_CFG, config).await
    }

    /// Issues `now` or `delayed`, whichever `start` needs.
    async fn start(
        &mut self,
        start: Start,
        now: Command,
        delayed: Command,
    ) -> Result<(), Spi, Irq> {
        let at = match start {
            Start::Now => {
                self.state = State::Busy;
                return self.command(now).await;
            }
            Start::At(at) => at,
        };
        let at = match now {
            Command::Rx => at,
            _ => at - self.calibration.tx_antenna_delay(),
        };
        self.write_u32(regs::DX_TIME, at.start_time()).await?;
        self.state = State::Busy;
        self.command(delayed).await?;

        // The chip warns if the time is over. If it is only just over, the chip
        // hangs instead: it says that it is sending, but no transmitter runs
        // (section 9.4).
        let passed = self.read_u32(regs::SYS_STATUS).await? & status::START_PASSED != 0;
        let stuck = !passed && {
            let state = self.read_u32(regs::SYS_STATE).await?;
            state >> 16 & 0xff == 0x0d && state & 0xf == 0
        };
        if passed || stuck {
            self.idle().await?;
            return Err(Error::StartPassed);
        }
        Ok(())
    }

    /// Waits for a reception to end and reads the frame. `None` means that it was
    /// stopped.
    async fn finish_receive<'a>(
        &mut self,
        buffer: &'a mut [u8],
        limit_ms: Option<u32>,
        stop: impl Future<Output = ()>,
    ) -> Result<Option<Frame<'a>>, Spi, Irq> {
        match self.wait(limit_ms, stop).await? {
            Waited::Interrupt => {}
            Waited::Expired => return Err(Error::NoResponse),
            Waited::Stopped => {
                self.idle().await?;
                return Ok(None);
            }
        }

        let events = self.read_u32(regs::SYS_STATUS).await?;
        let error = if events & status::RX_GOOD != 0 {
            (events & status::TIMESTAMP_DONE == 0).then_some(Error::BadFrame(BadFrame::Timestamp))
        } else if events & (status::RX_TIMEOUT | status::PREAMBLE_TIMEOUT) != 0
            // Only timeouts are left (see `Config::rx_events`). After one for the
            // preamble, the chip clears the event and listens again.
            || self.config.address.is_some()
        {
            Some(Error::Timeout)
        } else {
            Some(Error::BadFrame(BadFrame::from_events(events)))
        };
        if let Some(error) = error {
            self.finish_ack(events).await?;
            self.idle().await?;
            return Err(error);
        }

        let length = self.received_length().await?;
        let Some(payload) = buffer.get_mut(..length) else {
            self.finish_ack(events).await?;
            self.idle().await?;
            return Err(Error::BufferTooSmall(length));
        };
        self.read_into(regs::RX_BUFFER, payload).await?;
        self.finish_ack(events).await?;
        let StsFrame {
            received_at,
            clock_offset,
            signal,
        } = self.finish_arrival().await?;
        Ok(Some(Frame {
            payload,
            received_at,
            clock_offset,
            signal,
        }))
    }

    /// Waits until the acknowledgement of a received frame is out, if the chip sends one.
    async fn finish_ack(&mut self, events: u32) -> Result<(), Spi, Irq> {
        if !self.auto_ack || events & status::SENDING_ACK == 0 {
            return Ok(());
        }
        self.write_u32(regs::SYS_ENABLE, status::TX_DONE).await?;
        match self.wait(Some(FRAME_MS), pending()).await? {
            Waited::Interrupt => Ok(()),
            _ => Err(Error::NoResponse),
        }
    }

    /// How long the payload of the received frame is.
    async fn received_length(&mut self) -> Result<usize, Spi, Irq> {
        let info = self.read_u32(regs::RX_FINFO).await?;
        Ok((info as usize & 0x3ff).saturating_sub(2))
    }

    /// Reads when and how a frame came in, and ends the reception.
    async fn finish_arrival(&mut self) -> Result<StsFrame, Spi, Irq> {
        let arrival = self.read_arrival().await?;
        self.finish().await?;
        arrival.map_err(Error::BadFrame)
    }

    /// Reads when and how a frame came in. The inner error is a time that the chip
    /// doesn't trust.
    async fn read_arrival(&mut self) -> Result<core::result::Result<StsFrame, BadFrame>, Spi, Irq> {
        let (time, problem) = match self.sts(self.format) {
            None => {
                let [time @ .., _, _, flags] = self.read::<8>(regs::IP_TS).await?;
                let unreliable = flags & regs::IP_TS_UNRELIABLE != 0;
                (time, unreliable.then_some(BadFrame::Timestamp))
            }
            Some(length) => {
                let [time @ .., _, _, flags] = self.read::<8>(regs::STS_TS).await?;
                let status = self.read_u16(regs::STS_STS).await?;
                let unreliable = flags != 0 || !length.good_quality(status);
                (time, unreliable.then_some(BadFrame::Sts))
            }
        };
        let received_at = Instant::from_le_bytes(time);
        let mut diagnostics = [0; DIAGNOSTICS];
        self.read_into(regs::CIA_DIAG_0, &mut diagnostics).await?;
        let clock_offset =
            ClockOffset::from_register(u16::from_le_bytes([diagnostics[0], diagnostics[1]]));
        let signal = Signal::new(&diagnostics, self.read_u32(regs::DGC_DBG).await?);
        Ok(match problem {
            Some(problem) => Err(problem),
            None => Ok(StsFrame {
                received_at,
                clock_offset,
                signal,
            }),
        })
    }

    /// Gets the chip ready to send or receive a frame without data.
    async fn prepare_sts(&mut self) -> Result<(), Spi, Irq> {
        self.idle().await?;
        if self.config.sts.is_none() {
            return Err(Error::StsOff);
        }
        self.check_sts_key(Format::StsOnly)?;
        self.set_format(Format::StsOnly).await
    }

    /// Makes sure that the chip is ready to send or receive a frame with data.
    async fn prepare(&mut self) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.check_sts_key(Format::Data)
    }

    fn check_sts_key(&self, format: Format) -> Result<(), Spi, Irq> {
        if self.sts(format).is_some() && !self.has_sts_key {
            return Err(Error::NoStsKey);
        }
        Ok(())
    }

    /// Makes sure that the chip is awake and does nothing.
    async fn idle(&mut self) -> Result<(), Spi, Irq> {
        match self.state {
            State::Uninitialised | State::Asleep => Err(Error::NotRunning),
            State::Idle => Ok(()),
            State::Busy => {
                self.command(Command::Off).await?;
                self.finish().await
            }
        }
    }

    /// Clears all events, which also lowers the interrupt line.
    async fn finish(&mut self) -> Result<(), Spi, Irq> {
        self.write(regs::SYS_STATUS, &status::CLEAR_ALL).await?;
        self.state = State::Idle;
        Ok(())
    }

    /// Waits for the interrupt line, for at most `limit_ms` and until `stop`.
    async fn wait(
        &mut self,
        limit_ms: Option<u32>,
        stop: impl Future<Output = ()>,
    ) -> Result<Waited, Spi, Irq> {
        let delay = &mut self.delay;
        let expired = async {
            match limit_ms {
                Some(limit) => delay.delay_ms(limit).await,
                None => pending().await,
            }
        };
        match select3(self.irq.wait_for_high(), expired, stop).await {
            Either3::First(result) => result.map(|()| Waited::Interrupt).map_err(Error::Irq),
            Either3::Second(()) => Ok(Waited::Expired),
            Either3::Third(()) => Ok(Waited::Stopped),
        }
    }

    async fn read_otp(&mut self, address: u16) -> Result<u32, Spi, Irq> {
        self.write_u16(regs::OTP_CFG, otp_cfg::MANUAL).await?;
        self.write_u16(regs::OTP_ADDR, address).await?;
        self.write_u16(regs::OTP_CFG, otp_cfg::READ).await?;
        self.read_u32(regs::OTP_RDATA).await
    }

    async fn command(&mut self, command: Command) -> Result<(), Spi, Irq> {
        self.send(&command.header()).await?;
        self.check_write().await
    }

    /// Writes any number of bytes.
    async fn write_from(&mut self, reg: Reg, data: &[u8]) -> Result<(), Spi, Irq> {
        let header = reg.header(true);
        let end;
        let mut operations = [
            Operation::Write(&header),
            Operation::Write(data),
            Operation::Write(&[]),
        ];
        let operations = if self.sends_checksum {
            end = [checksum(checksum(0, &header), data)];
            operations[2] = Operation::Write(&end);
            &mut operations[..]
        } else {
            &mut operations[..2]
        };
        self.spi.transaction(operations).await.map_err(Error::Spi)?;
        self.check_write().await
    }

    /// Reads any number of bytes.
    async fn read_into(&mut self, reg: Reg, data: &mut [u8]) -> Result<(), Spi, Irq> {
        let header = reg.header(false);
        self.spi
            .transaction(&mut [Operation::Write(&header), Operation::Read(data)])
            .await
            .map_err(Error::Spi)?;
        self.note_read(&header, data);
        self.check_read().await
    }

    /// Writes a register that is not longer than 16 bytes. One transfer is a
    /// lot faster than separate ones for the header and the data.
    async fn write(&mut self, reg: Reg, data: &[u8]) -> Result<(), Spi, Irq> {
        self.write_last(reg, data).await?;
        self.check_write().await
    }

    /// Like [`write`](Self::write), but does not talk to the chip after it.
    async fn write_last(&mut self, reg: Reg, data: &[u8]) -> Result<(), Spi, Irq> {
        let mut bytes = [0; HEADER + 16];
        let (header, rest) = bytes.split_at_mut(HEADER);
        header.copy_from_slice(&reg.header(true));
        rest[..data.len()].copy_from_slice(data);
        self.send(&bytes[..HEADER + data.len()]).await
    }

    /// Sends a whole write or command of at most 18 bytes, and its checksum if the chip
    /// wants one.
    async fn send(&mut self, bytes: &[u8]) -> Result<(), Spi, Irq> {
        let mut with_checksum = [0; HEADER + 16 + 1];
        let bytes = if self.sends_checksum {
            with_checksum[..bytes.len()].copy_from_slice(bytes);
            with_checksum[bytes.len()] = checksum(0, bytes);
            &with_checksum[..=bytes.len()]
        } else {
            bytes
        };
        self.spi.write(bytes).await.map_err(Error::Spi)
    }

    /// Asks the chip whether the last write or command came through.
    async fn check_write(&mut self) -> Result<(), Spi, Irq> {
        if !self.sends_checksum {
            return Ok(());
        }
        // One wrong bit turns a write into a read. The chip does not mind, but this
        // register is then not from our own last read any more.
        let expected = self.last_read;
        let [last_read] = self.read_unchecked(regs::SPI_RD_CRC).await?;
        self.check(last_read == expected)?;
        let [status] = self.read_unchecked(regs::SYS_STATUS).await?;
        self.check(status & status::SPI_CHECKSUM_ERROR == 0)
    }

    /// Asks the chip whether the last read came through.
    async fn check_read(&mut self) -> Result<(), Spi, Irq> {
        if !self.sends_checksum {
            return Ok(());
        }
        let expected = self.last_read;
        let [last_read] = self.read_unchecked(regs::SPI_RD_CRC).await?;
        self.check(last_read == expected)
    }

    /// Remembers what the chip's checksum of this read must be.
    fn note_read(&mut self, header: &[u8], data: &[u8]) {
        if self.sends_checksum {
            self.last_read = checksum(checksum(0, header), data);
        }
    }

    fn check(&mut self, good: bool) -> Result<(), Spi, Irq> {
        if good {
            return Ok(());
        }
        // Whatever the chip got instead may have changed any register.
        self.state = State::Uninitialised;
        Err(Error::SpiChecksum)
    }

    async fn write_u16(&mut self, reg: Reg, value: u16) -> Result<(), Spi, Irq> {
        self.write(reg, &value.to_le_bytes()).await
    }

    async fn write_u32(&mut self, reg: Reg, value: u32) -> Result<(), Spi, Irq> {
        self.write(reg, &value.to_le_bytes()).await
    }

    /// Reads a register that is not longer than eight bytes.
    async fn read<const N: usize>(&mut self, reg: Reg) -> Result<[u8; N], Spi, Irq> {
        let data = self.read_unchecked(reg).await?;
        self.check_read().await?;
        Ok(data)
    }

    async fn read_unchecked<const N: usize>(&mut self, reg: Reg) -> Result<[u8; N], Spi, Irq> {
        let mut bytes = [0; HEADER + 8];
        bytes[..HEADER].copy_from_slice(&reg.header(false));
        self.spi
            .transfer_in_place(&mut bytes[..HEADER + N])
            .await
            .map_err(Error::Spi)?;
        let mut data = [0; N];
        data.copy_from_slice(&bytes[HEADER..][..N]);
        self.note_read(&reg.header(false), &data);
        Ok(data)
    }

    async fn read_u16(&mut self, reg: Reg) -> Result<u16, Spi, Irq> {
        self.read(reg).await.map(u16::from_le_bytes)
    }

    async fn read_u32(&mut self, reg: Reg) -> Result<u32, Spi, Irq> {
        self.read(reg).await.map(u32::from_le_bytes)
    }

    async fn read_instant(&mut self, reg: Reg) -> Result<Instant, Spi, Irq> {
        self.read(reg).await.map(Instant::from_le_bytes)
    }
}

/// Continues the checksum of a transfer on the SPI bus, which starts at zero: CRC-8 with
/// the polynomial x⁸ + x² + x + 1.
fn checksum(start: u8, bytes: &[u8]) -> u8 {
    /// What four bits in the top half turn into. Bit by bit is several times slower.
    const TABLE: [u8; 16] = {
        let mut table = [0; 16];
        let mut index = 0;
        while index < 16 {
            // The polynomial has no terms from x³ to x⁷, so nothing comes back in.
            let bits = index as u8;
            table[index] = bits << 2 ^ bits << 1 ^ bits;
            index += 1;
        }
        table
    };
    bytes.iter().fold(start, |sum, byte| {
        let sum = sum ^ byte;
        let sum = sum << 4 ^ TABLE[usize::from(sum >> 4)];
        sum << 4 ^ TABLE[usize::from(sum >> 4)]
    })
}

/// An OTP word, or `None` if nobody wrote it.
fn programmed(word: u32) -> Option<u32> {
    (word != 0 && word != u32::MAX).then_some(word)
}

/// A timeout in the chip's units of 512 / 499.2 µs, rounded up. Zero means none,
/// and `None` that it does not fit in the chip's 20 bits.
fn timeout_units(timeout: Option<Duration>) -> Option<u32> {
    let Some(timeout) = timeout else {
        return Some(0);
    };
    let units = timeout
        .as_nanos()
        .checked_mul(4992)?
        .div_ceil(5120 * 1000)
        .max(1);
    u32::try_from(units).ok().filter(|&units| units < 1 << 20)
}

/// When to give up on a chip that should have sent a frame by now.
fn limit_ms(start: Start) -> u32 {
    match start {
        Start::Now => FRAME_MS,
        Start::At(_) => LONGEST_WAIT_MS,
    }
}

/// How long to set the sleep counter for `time`, if the slow clock has this period.
fn sleep_steps(time: Duration, period: u16) -> Option<u16> {
    // One step is 4096 periods. There are 38.4 periods of the crystal in a microsecond.
    let step = u128::from(period) * 4096 * 10;
    let steps = (time.as_micros() * 384 + step / 2) / step;
    u16::try_from(steps.max(1)).ok()
}

/// When to give up on a chip that should have timed out by now.
fn rx_limit_ms(start: Start, timeout: Option<Duration>) -> Option<u32> {
    // The chip refuses timeouts that do not fit here.
    timeout.map(|timeout| limit_ms(start) + FRAME_MS + timeout.as_millis() as u32)
}
