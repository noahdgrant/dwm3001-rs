use core::fmt;

/// Why a [`Session`](crate::Session) cannot have these parameters.
///
/// Later versions can add more, so a `match` needs a `_` arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ParamsError {
    /// A slot or a block has no length.
    ZeroDuration,
    /// The round has too few slots for all frames: it needs 6, or 5 without the
    /// result report.
    RoundTooShort,
    /// The round is longer than the block.
    RoundTooLong,
    /// The block has more slots than a 32-bit number can count.
    BlockTooLong,
    /// The two addresses are the same, or one is 0xffff, which stands for everyone.
    Address,
}

impl fmt::Display for ParamsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroDuration => "a slot or block has no length",
            Self::RoundTooShort => "the round has too few slots",
            Self::RoundTooLong => "the round is longer than the block",
            Self::BlockTooLong => "the block has too many slots",
            Self::Address => "the addresses are not usable",
        })
    }
}

impl core::error::Error for ParamsError {}

/// Why a received frame is of no use.
///
/// Later versions can add more, so a `match` needs a `_` arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ReadError {
    /// It is not a frame of this protocol. Nothing is known about who sent it.
    NotAFrame,
    /// It is for another device.
    WrongAddress,
    /// It belongs to another session.
    WrongSession,
    /// It belongs to another slot, or its STS index is not one of this session.
    WrongIndex,
    /// It was changed on the way, or the sender has other
    /// [parameters](crate::Params).
    NotAuthentic,
    /// It is authentic, but does not hold the expected kind of message.
    WrongMessage,
    /// The message is authentic, but breaks a rule of the protocol.
    BadMessage,
    /// The measurement report has no times for this controlee.
    NotInReport,
    /// The [`Schedule`](crate::Schedule) has no slot for this message.
    NotScheduled,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAFrame => "not a frame of this protocol",
            Self::WrongAddress => "the frame is for another device",
            Self::WrongSession => "the frame belongs to another session",
            Self::WrongIndex => "the frame has an unexpected STS index",
            Self::NotAuthentic => "the frame is not authentic",
            Self::WrongMessage => "the frame holds another kind of message",
            Self::BadMessage => "the message is not valid",
            Self::NotInReport => "the report has no times for this controlee",
            Self::NotScheduled => "the round has no slot for this message",
        })
    }
}

impl core::error::Error for ReadError {}
