use core::time::Duration;

/// When to stop waiting for a frame. Both times count from when the chip starts to
/// listen.
///
/// Where a call takes a timeout, you can also give it an `Option<Duration>`, which is
/// the same as only [`frame`](Self::frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Timeout {
    /// Stop when a frame has not ended by then, up to 1.07 seconds.
    pub frame: Option<Duration>,
    /// Stop when no preamble has started by then. If you know when a frame would
    /// come, this saves power when it does not.
    ///
    /// The chip has to hear a part of the preamble to notice it. For an answer that
    /// comes a fixed time after your frame, that time is a good choice: it is when the
    /// preamble ends.
    pub start: Option<Duration>,
}

impl From<Option<Duration>> for Timeout {
    fn from(frame: Option<Duration>) -> Self {
        Self { frame, start: None }
    }
}
