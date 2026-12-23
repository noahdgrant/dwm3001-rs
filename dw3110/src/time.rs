//! The chip's clock: 40 bits, 63.8976 GHz, about 15.65 ps per tick. It wraps
//! around every 17.2 seconds, and stops while the chip sleeps.

use core::ops::{Add, Sub};
use core::time::Duration;

const MASK: u64 = (1 << 40) - 1;

/// A moment on this chip's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Instant(u64);

/// A length of time in clock ticks of about 15.65 ps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Ticks(u64);

impl Instant {
    /// Makes an instant from a clock value. Only the low 40 bits count.
    pub const fn from_ticks(ticks: u64) -> Self {
        Self(ticks & MASK)
    }

    /// The clock value, below 2⁴⁰.
    pub const fn ticks(self) -> u64 {
        self.0
    }

    /// The time since `earlier`, which must be less than 17.2 seconds ago.
    pub const fn since(self, earlier: Instant) -> Ticks {
        Ticks(self.0.wrapping_sub(earlier.0) & MASK)
    }

    pub(crate) const fn from_le_bytes(b: [u8; 5]) -> Self {
        Self(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], 0, 0, 0]))
    }

    /// The top 32 bits, which is how the chip takes start times. It ignores the
    /// lowest of those bits.
    pub(crate) const fn start_time(self) -> u32 {
        (self.0 >> 8) as u32 & !1
    }
}

impl Add<Ticks> for Instant {
    type Output = Instant;

    fn add(self, rhs: Ticks) -> Instant {
        Instant::from_ticks(self.0.wrapping_add(rhs.0))
    }
}

impl Sub<Ticks> for Instant {
    type Output = Instant;

    fn sub(self, rhs: Ticks) -> Instant {
        Instant::from_ticks(self.0.wrapping_sub(rhs.0))
    }
}

impl Add for Ticks {
    type Output = Ticks;

    fn add(self, rhs: Ticks) -> Ticks {
        Ticks(self.0 + rhs.0)
    }
}

/// Rounds up to a nanosecond.
impl From<Ticks> for Duration {
    fn from(ticks: Ticks) -> Self {
        // 63.8976 ticks in a nanosecond.
        let (seconds, rest) = (ticks.0 / 63_897_600_000, ticks.0 % 63_897_600_000);
        Self::from_secs(seconds) + Self::from_nanos((rest * 10_000).div_ceil(638_976))
    }
}

impl Ticks {
    /// Makes a length of time from a number of ticks.
    pub const fn new(ticks: u64) -> Self {
        Self(ticks)
    }

    /// Makes a length of time from microseconds.
    pub const fn from_micros(micros: u32) -> Self {
        Self(micros as u64 * 638_976 / 10)
    }

    /// The number of ticks.
    pub const fn get(self) -> u64 {
        self.0
    }
}
