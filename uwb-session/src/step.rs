//! What a [`Controller`](crate::Controller) or [`Controlee`](crate::Controlee) and its
//! caller tell each other.

use core::fmt;
use core::num::NonZeroU32;

use crate::{Frame, Instant, RangingResult, ReadError, Rmarker, Sts, Window};

/// What to do with the radio next.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Step {
    /// Send a data frame (SP0). Then report [`Outcome::Sent`].
    Send {
        /// The frame, without the FCS.
        frame: Frame,
        /// When to send it. A radio may round this by a few nanoseconds.
        at: Rmarker,
    },
    /// Send a ranging frame (SP3). Then report [`Outcome::Sent`].
    SendSts {
        /// The key and V to load before.
        sts: Sts,
        /// When to send it. A radio may round this by a few nanoseconds.
        at: Rmarker,
    },
    /// Receive a data frame (SP0). Then report [`Outcome::Received`].
    ///
    /// If the window is already open, start at once: a frame may still come. This happens
    /// after a frame that was damaged or not the right one, because then this step can
    /// come again. If the window has closed, report [`Outcome::TooLate`].
    Receive {
        /// When to listen.
        window: Window,
    },
    /// Receive a ranging frame (SP3). Then report [`Outcome::ReceivedSts`].
    ///
    /// If the window is already open, start at once: a frame may still come. If it has
    /// closed, report [`Outcome::TooLate`].
    ReceiveSts {
        /// The key and V to load before.
        sts: Sts,
        /// When to listen.
        window: Window,
    },
    /// Listen for a data frame (SP0) without a break, starting now. Then report
    /// [`Outcome::Received`].
    ///
    /// After a frame that was damaged or not for this session, this comes again.
    Search {
        /// Report [`Outcome::Nothing`] if there was no frame by then. `None` has no
        /// limit.
        until: Option<Instant>,
    },
    /// The next step is too far away for the radio's clock, which wraps. Do nothing
    /// until then, and report [`Outcome::Waited`]. A little later is fine.
    ///
    /// This only happens if there are more than 4 seconds between rounds.
    Wait {
        /// When to go on.
        until: Instant,
    },
    /// The session is over. This does not change any more.
    Finished(End),
}

/// How a [`Step`] went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Outcome<'a> {
    /// The frame was sent.
    Sent {
        /// When it really was sent, after any rounding by the radio.
        at: Rmarker,
    },
    /// A data frame came in, and its FCS is right.
    Received {
        /// When it came in.
        at: Rmarker,
        /// The frame, without the FCS. It can be any frame: this crate checks it.
        frame: &'a [u8],
    },
    /// A ranging frame came in. Only report this if the radio found the expected STS
    /// with a good quality and a valid timestamp. Otherwise it is
    /// [`Damaged`](Self::Damaged).
    ReceivedSts {
        /// When it came in.
        at: Rmarker,
    },
    /// No frame came in time.
    Nothing,
    /// Something came in, but was damaged, of the wrong kind, or had a bad STS.
    Damaged,
    /// It was too late to start this step in time.
    TooLate,
    /// The time to [wait](Step::Wait) is over.
    Waited,
}

/// How a round went.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct RoundReport {
    /// The block of the round, counted from the start of the session. While a controlee
    /// does not hear the controller, it goes on counting by its own clock.
    pub block: u32,
    /// What was measured, or why nothing was.
    ///
    /// On the controller, the time of flight is missing if the controlee did not send
    /// it.
    pub result: Result<RangingResult, Failure>,
}

/// Why a round failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Failure {
    /// The message where it failed.
    pub message: Message,
    /// What was wrong.
    pub cause: Cause,
}

/// The messages of a round, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Message {
    /// The controller tells the plan of the round.
    Control,
    /// The first ranging frame, from the controller.
    Initiation,
    /// The second ranging frame, from the controlee.
    Response,
    /// The third ranging frame, from the controller.
    Final,
    /// The controller sends its times.
    Report,
    /// The controlee sends the time of flight.
    Result,
}

/// What was wrong with a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Cause {
    /// It did not come.
    Nothing,
    /// It came in damaged. If this happens to every
    /// [`Initiation`](Message::Initiation), check [`VUpper`](crate::VUpper).
    Damaged,
    /// It was not a valid message.
    Invalid(ReadError),
    /// A valid control message came at the right time, but for another round. Someone
    /// sends a recorded one, or the controller started again. In that case the controlee
    /// follows it after a few rounds.
    OtherRound,
    /// It was too late to send or receive it.
    TooLate,
    /// The timestamps of the ranging frames are in the wrong order, or more than 67 ms
    /// apart.
    Timestamps,
    /// The [`Outcome`] does not fit the [`Step`].
    WrongOutcome,
}

/// Why a session is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum End {
    /// The controller stopped it.
    Stopped,
    /// Too many rounds in a row failed.
    Failed,
    /// [`Limits::rounds`] was reached.
    Done,
    /// The controller used up all STS indices. That takes at least 49 days with slots
    /// of 2 ms.
    IndexUsedUp,
}

/// When a [`Controller`](crate::Controller) ends a session by itself. Without a limit, it
/// goes on until [`stop`](crate::Controller::stop).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Limits {
    /// End after this many failed rounds in a row. That includes rounds that did not
    /// start because it was too late. The controlee is not told, as it probably would not
    /// hear it.
    pub failed_rounds: Option<NonZeroU32>,
    /// End after this many rounds, whatever their result. The controlee is told to stop.
    /// Rounds that did not start do not count.
    pub rounds: Option<NonZeroU32>,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.message {
            Message::Control => "control message",
            Message::Initiation => "ranging initiation",
            Message::Response => "ranging response",
            Message::Final => "ranging final",
            Message::Report => "measurement report",
            Message::Result => "result report",
        };
        write!(f, "{message}: ")?;
        match self.cause {
            Cause::Nothing => f.write_str("nothing came"),
            Cause::Damaged => f.write_str("it was damaged"),
            Cause::Invalid(error) => error.fmt(f),
            Cause::OtherRound => f.write_str("it is for another round"),
            Cause::TooLate => f.write_str("it was too late for it"),
            Cause::Timestamps => f.write_str("the timestamps do not fit together"),
            Cause::WrongOutcome => f.write_str("the outcome does not fit the step"),
        }
    }
}

impl core::error::Error for Failure {}

impl Cause {
    /// Why an outcome is not the one that a step needs.
    pub(crate) fn of(outcome: Outcome<'_>) -> Self {
        match outcome {
            Outcome::Nothing => Self::Nothing,
            Outcome::Damaged => Self::Damaged,
            Outcome::TooLate => Self::TooLate,
            Outcome::Sent { .. }
            | Outcome::Received { .. }
            | Outcome::ReceivedSts { .. }
            | Outcome::Waited => Self::WrongOutcome,
        }
    }
}

/// Counts failed rounds in a row.
#[derive(Clone, Debug)]
pub(crate) struct Failures {
    limit: Option<NonZeroU32>,
    count: u32,
}

impl Failures {
    pub(crate) const fn new(limit: Option<NonZeroU32>) -> Self {
        Self { limit, count: 0 }
    }

    /// Counts a round. Returns whether the limit is reached.
    pub(crate) fn add(&mut self, failed: bool) -> bool {
        self.count = if failed {
            self.count.saturating_add(1)
        } else {
            0
        };
        self.limit.is_some_and(|limit| self.count >= limit.get())
    }
}
