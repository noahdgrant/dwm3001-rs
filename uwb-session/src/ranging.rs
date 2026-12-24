//! Time of flight from the times of the ranging frames.

/// Radio timestamps have 40 bits.
const CLOCK_MASK: u64 = (1 << 40) - 1;
/// The distance light travels in air in one unit of time, in metres.
const METRES_PER_RCTU: f32 = (299_702_547.0 / 63_897_600_000.0_f64) as f32;

/// The two times that a device measures in a round, by its own clock.
///
/// They are in ranging counter time units (RCTU) of 1/63.8976 GHz, about 15.65 ps,
/// which is what most UWB radios count in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Intervals {
    /// From sending a frame to receiving the answer.
    pub round_trip: u32,
    /// From receiving a frame to sending the answer.
    pub reply: u32,
}

impl Intervals {
    /// The times of the controller, from its timestamps: when it sent the initiation,
    /// received the response, and sent the final frame.
    ///
    /// Timestamps are those of the end of the SFD (RMARKER) at the antenna, from a
    /// 40-bit counter that may wrap. `None` means that two are more than 67 ms apart,
    /// which does not fit in a report, or are in the wrong order.
    pub fn of_controller(sent: u64, received: u64, sent_final: u64) -> Option<Self> {
        Some(Self {
            round_trip: interval(sent, received)?,
            reply: interval(received, sent_final)?,
        })
    }

    /// The times of the controlee, from its timestamps: when it received the
    /// initiation, sent the response, and received the final frame. Otherwise like
    /// [`of_controller`](Self::of_controller).
    pub fn of_controlee(received: u64, sent: u64, received_final: u64) -> Option<Self> {
        Some(Self {
            reply: interval(received, sent)?,
            round_trip: interval(sent, received_final)?,
        })
    }
}

fn interval(from: u64, to: u64) -> Option<u32> {
    u32::try_from(to.wrapping_sub(from) & CLOCK_MASK).ok()
}

/// How long the signal takes from one device to the other.
///
/// Devices that are very close can give a result slightly below zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TimeOfFlight {
    /// The size always fits in a `u32`.
    rctu: i64,
}

impl TimeOfFlight {
    /// From a number of RCTU, about 15.65 ps each.
    pub const fn from_rctu(rctu: i32) -> Self {
        Self { rctu: rctu as i64 }
    }

    /// The number of RCTU, about 15.65 ps each.
    pub const fn rctu(self) -> i64 {
        self.rctu
    }

    /// The distance in metres, for the speed of light in air.
    pub fn metres(self) -> f32 {
        self.rctu as f32 * METRES_PER_RCTU
    }

    pub(crate) fn positive(magnitude: u32) -> Self {
        Self {
            rctu: magnitude.into(),
        }
    }

    pub(crate) fn negative(magnitude: u32) -> Self {
        Self {
            rctu: -i64::from(magnitude),
        }
    }
}

/// The time of flight from the times of both devices (double-sided two-way ranging).
/// Clock errors almost cancel out.
///
/// The order of the devices does not matter. The result is rounded towards zero. It
/// is zero if all times are zero, which no real round gives.
pub fn time_of_flight(controller: Intervals, controlee: Intervals) -> TimeOfFlight {
    let product = |a: u32, b: u32| u64::from(a) * u64::from(b);
    let rounds = product(controller.round_trip, controlee.round_trip);
    let replies = product(controller.reply, controlee.reply);
    let sum = [controller, controlee]
        .iter()
        .map(|side| u64::from(side.round_trip) + u64::from(side.reply))
        .sum::<u64>();

    // The products need all 64 bits, so their difference would not fit in an `i64`.
    // The quotient is less than 2^31.
    let magnitude = rounds.abs_diff(replies).checked_div(sum).unwrap_or(0) as i64;
    TimeOfFlight {
        rctu: if rounds < replies {
            -magnitude
        } else {
            magnitude
        },
    }
}
