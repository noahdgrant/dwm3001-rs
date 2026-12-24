use core::fmt;

use crate::regs::status;

/// What went wrong.
///
/// Later versions can add more, so a `match` needs a `_` arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<Spi, Irq> {
    /// The SPI bus failed.
    Spi(Spi),
    /// Data got damaged on the SPI bus. Only a driver
    /// [`with_spi_checksum`](crate::Dw3110::with_spi_checksum) can tell. Reset the
    /// chip and call [`init`](crate::Dw3110::init).
    SpiChecksum,
    /// The interrupt pin failed.
    Irq(Irq),
    /// The chip did not report that it is ready. Reset it before
    /// [`init`](crate::Dw3110::init), and check the wiring.
    NotReady,
    /// Something else than a DW3110 answered, with this device ID.
    WrongDevice(u32),
    /// The chip's PLL did not lock.
    PllUnlocked,
    /// The chip could not calibrate its receiver.
    CalibrationFailed,
    /// The driver needs [`init`](crate::Dw3110::init) or
    /// [`wake`](crate::Dw3110::wake) first.
    NotRunning,
    /// [`Config::sts`](crate::Config::sts) is on, but there is no key since the
    /// last [`init`](crate::Dw3110::init) or [`wake`](crate::Dw3110::wake). Call
    /// [`set_sts`](crate::Dw3110::set_sts) first.
    NoStsKey,
    /// [`Config::sts`](crate::Config::sts) is off, so a key does nothing.
    StsOff,
    /// The payload does not fit in a frame.
    PayloadTooLong,
    /// The received payload does not fit in the buffer. This is its length.
    BufferTooSmall(usize),
    /// The chip cannot time this long. The limit is about 1.07 seconds for a frame,
    /// 533 ms or more for its start, and at least two hours to sleep.
    TimeoutTooLong,
    /// The start time was too close or already over. Nothing was sent.
    StartPassed,
    /// Another board was sending. Nothing was sent.
    ChannelBusy,
    /// No frame came in time.
    Timeout,
    /// No acknowledgement came. The other board may still have received the frame.
    NoAck,
    /// A frame came in damaged, or noise looked like one.
    BadFrame(BadFrame),
    /// The encrypted frame does not have the right tag: see
    /// [`decrypt`](crate::Dw3110::decrypt).
    NotAuthentic,
    /// The chip stopped answering. Reset it and call
    /// [`init`](crate::Dw3110::init).
    NoResponse,
}

/// How a received frame was damaged.
///
/// Later versions can add more, so a `match` needs a `_` arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BadFrame {
    /// There was a preamble, but no start of frame. Noise often causes this.
    NoStart,
    /// The PHY header was damaged.
    Header,
    /// The payload was too damaged to decode.
    Payload,
    /// The checksum was wrong.
    Checksum,
    /// The frame was fine, but the chip could not work out when it came in, or
    /// does not trust the time that it found.
    Timestamp,
    /// The frame was fine, but its scrambled timestamp sequence (STS) was not the
    /// expected one, or too weak to trust. The other board has another key or
    /// nonce, the signal is bad, or someone is attacking.
    Sts,
}

impl BadFrame {
    /// From the events after a frame that was not good.
    pub(crate) fn from_events(events: u32) -> Self {
        if events & status::SFD_TIMEOUT != 0 {
            Self::NoStart
        } else if events & status::PHR_ERROR != 0 {
            Self::Header
        } else if events & status::REED_SOLOMON_ERROR != 0 {
            Self::Payload
        } else {
            Self::Checksum
        }
    }
}

impl<Spi: fmt::Debug, Irq: fmt::Debug> fmt::Display for Error<Spi, Irq> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Spi(e) => write!(f, "SPI error: {e:?}"),
            Error::SpiChecksum => f.write_str("data got damaged on the SPI bus"),
            Error::Irq(e) => write!(f, "interrupt pin error: {e:?}"),
            Error::NotReady => f.write_str("the chip is not ready"),
            Error::WrongDevice(id) => write!(f, "unexpected device ID {id:#010x}"),
            Error::PllUnlocked => f.write_str("the PLL did not lock"),
            Error::CalibrationFailed => f.write_str("the receiver calibration failed"),
            Error::NotRunning => f.write_str("the chip is asleep or not initialised"),
            Error::NoStsKey => f.write_str("the STS has no key"),
            Error::StsOff => f.write_str("the STS is off"),
            Error::PayloadTooLong => f.write_str("the payload is too long"),
            Error::BufferTooSmall(n) => write!(f, "the buffer is too small for {n} bytes"),
            Error::TimeoutTooLong => f.write_str("the timeout is too long"),
            Error::StartPassed => f.write_str("the start time has passed"),
            Error::NoAck => f.write_str("no acknowledgement came"),
            Error::ChannelBusy => f.write_str("another board was sending"),
            Error::Timeout => f.write_str("no frame came in time"),
            Error::BadFrame(e) => write!(f, "bad frame: {e:?}"),
            Error::NotAuthentic => f.write_str("the encrypted frame is not authentic"),
            Error::NoResponse => f.write_str("the chip stopped responding"),
        }
    }
}

impl<Spi: fmt::Debug, Irq: fmt::Debug> core::error::Error for Error<Spi, Irq> {}
