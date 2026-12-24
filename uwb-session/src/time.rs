//! Moments on the radio's clock.
//!
//! All times are in ranging counter time units (RCTU) of 1/63.8976 GHz.

const CLOCK_MASK: u64 = (1 << 40) - 1;
/// The unit of slot lengths. 1200 of them are 1 ms.
pub(crate) const RSTU: u64 = 416 * 128;
/// Preamble and SFD: 72 symbols of 508 chips, 73.27 µs.
const PREAMBLE: u64 = 72 * 508 * 128;
/// How long after the start of their slot all frames but the control message start:
/// 2 µs.
const SEND_OFFSET: u64 = 127_795;
/// How long after the start of a slot to wait for a preamble: 98 µs.
const PREAMBLE_WAIT: u64 = 6_261_965;
/// How far ahead a step can be: 4.3 s, a quarter of the range of the clock. A radio
/// can tell the future from the past within half of the range, so this leaves the
/// caller some time.
pub(crate) const HORIZON: u64 = 1 << 38;

/// A moment on the clock of the radio, in RCTU of about 15.65 ps.
///
/// The clock has 40 bits, so it wraps every 17.2 seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Instant(u64);

impl Instant {
    /// Makes an instant from a clock value. Only the low 40 bits count.
    pub const fn from_rctu(rctu: u64) -> Self {
        Self(rctu & CLOCK_MASK)
    }

    /// The clock value, below 2^40.
    pub const fn rctu(self) -> u64 {
        self.0
    }

    /// The time since `earlier` in RCTU. It must be less than 17.2 seconds ago.
    pub const fn since(self, earlier: Self) -> u64 {
        self.0.wrapping_sub(earlier.0) & CLOCK_MASK
    }
}

/// When a frame starts: the first symbol of its preamble is at the antenna.
///
/// Slots count from here. See also [`Rmarker`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct FrameStart(pub Instant);

/// The ranging marker of a frame: the end of its start-of-frame delimiter (SFD) is at
/// the antenna.
///
/// This is what radios timestamp. It is 73.27 µs after the [`FrameStart`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Rmarker(pub Instant);

impl FrameStart {
    /// The ranging marker of the same frame.
    pub const fn rmarker(self) -> Rmarker {
        Rmarker(Instant::from_rctu(self.0.0 + PREAMBLE))
    }
}

impl Rmarker {
    /// The start of the same frame.
    pub const fn frame_start(self) -> FrameStart {
        FrameStart(Instant::from_rctu(self.0.0.wrapping_sub(PREAMBLE)))
    }
}

/// When to have the receiver on for a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Window {
    /// The receiver has to be on from here.
    pub open: Instant,
    /// Give up if no preamble was found by then. If there was one, wait for the end of
    /// the frame.
    pub close: Instant,
}

impl Window {
    /// From [`open`](Self::open) to [`close`](Self::close), in RCTU.
    pub const fn length(self) -> u64 {
        self.close.since(self.open)
    }
}

/// A moment on the same clock, but one that does not wrap.
///
/// The low 40 bits are those of the clock. The rest starts at a value that leaves
/// room to go back, and lasts for years.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Moment(u64);

impl Moment {
    pub(crate) const fn first(at: Instant) -> Self {
        Self(1 << 62 | at.0)
    }

    pub(crate) const fn instant(self) -> Instant {
        Instant::from_rctu(self.0)
    }

    /// The moment closest to this one when the clock shows `at`.
    pub(crate) fn closest(self, at: Instant) -> Self {
        let ahead = at.since(self.instant());
        if ahead <= CLOCK_MASK / 2 {
            self.plus(ahead)
        } else {
            self.minus(CLOCK_MASK + 1 - ahead)
        }
    }

    pub(crate) const fn plus(self, rctu: u64) -> Self {
        Self(self.0.saturating_add(rctu))
    }

    pub(crate) const fn minus(self, rctu: u64) -> Self {
        Self(self.0.saturating_sub(rctu))
    }

    /// Where to stop on the way to `target`, if that is too far for one step.
    pub(crate) fn stop_before(self, target: Self) -> Option<Self> {
        (target > self.plus(HORIZON)).then(|| self.plus(HORIZON / 2))
    }
}

/// The largest difference between two clocks to expect after this time: 100 ppm.
pub(crate) const fn drift(rctu: u64) -> u64 {
    rctu / 10_000
}

/// The receive window for a frame that starts at `start`, or up to `margin` earlier or
/// later.
pub(crate) fn window(start: Moment, margin: u64) -> Window {
    Window {
        open: start.minus(margin).instant(),
        close: start.plus(PREAMBLE_WAIT + margin).instant(),
    }
}

/// The slots of one round.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slots {
    pub(crate) round_start: Moment,
    pub(crate) length: u64,
}

impl Slots {
    fn offset(&self, slot: u8) -> u64 {
        u64::from(slot) * self.length
    }

    /// When to send in this slot. Not for the control message.
    pub(crate) fn send(&self, slot: u8) -> Rmarker {
        let start = self.round_start.plus(self.offset(slot) + SEND_OFFSET);
        FrameStart(start.instant()).rmarker()
    }

    /// When to receive in this slot. Not for the control message.
    pub(crate) fn receive(&self, slot: u8) -> Window {
        let offset = self.offset(slot);
        window(self.round_start.plus(offset), drift(offset))
    }
}
