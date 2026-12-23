//! Distance from message times.
//!
//! Two boards measure their distance by sending each other frames and comparing
//! the times. These functions do the arithmetic; how the times get from one
//! board to the other is up to your protocol.
//!
//! The results are in metres. Boards that are very close can give a result
//! slightly below zero.
//!
//! Expect a wrong result now and then, metres too short, when the chip gets the
//! time of a frame wrong. Use the median of a few results, or drop those that
//! are far from the ones around them.
//!
//! When something blocks the straight line between the antennas, even a hand,
//! the chip can time a reflection instead. Results are then too long, and
//! filtering does not help if it happens to most frames. The angle of the
//! antennas matters too: turning one of two boards that were 1.2 m apart changed
//! the result from 1.7 m to 1.35 m. The [`Signal`](crate::Signal) of a frame gives a hint.
//!
//! To rely on a distance when someone may want to fake it, see
//! [secure ranging](crate#secure-ranging).

use crate::ClockOffset;
use crate::time::Ticks;

/// The distance light travels in air in one tick, in metres.
const METRES_PER_TICK: f32 = (299_702_547.0 / 63_897_600_000.0_f64) as f32;

/// Distance from one frame and its answer (single-sided two-way ranging).
///
/// - `round` is the time from sending the frame to receiving the answer, on the
///   board that calls this.
/// - `reply` is the time from receiving the frame to sending the answer, on the
///   other board.
/// - `offset` is the [clock offset](crate::Frame::clock_offset) that came with
///   the answer.
pub fn single_sided(round: Ticks, reply: Ticks, offset: ClockOffset) -> f32 {
    let (round, reply) = (i128::from(round.get()), i128::from(reply.get()));
    // round - reply × (1 - offset), in units of 2⁻²⁶ ticks.
    let twice = ((round - reply) << 26) + reply * i128::from(offset.raw());
    twice as f32 / (1u64 << 27) as f32 * METRES_PER_TICK
}

/// Distance from three frames (double-sided two-way ranging). Clock errors
/// almost cancel out, so this needs no clock offset.
///
/// Board A sends, board B answers, board A answers that:
///
/// - `round_a` is the time from A's first frame to B's answer, measured by A.
/// - `reply_b` is the time B took to answer, measured by B.
/// - `round_b` is the time from B's answer to A's second frame, measured by B.
/// - `reply_a` is the time A took to answer, measured by A.
pub fn double_sided(round_a: Ticks, reply_b: Ticks, round_b: Ticks, reply_a: Ticks) -> f32 {
    let [round_a, reply_b, round_b, reply_a] =
        [round_a, reply_b, round_b, reply_a].map(|t| i128::from(t.get()));
    let sum = round_a + reply_b + round_b + reply_a;
    if sum == 0 {
        return 0.0;
    }
    let ticks = (round_a * round_b - reply_a * reply_b) as f32 / sum as f32;
    ticks * METRES_PER_TICK
}

/// How far the antenna delays are off, from a distance that you know. Both are in
/// metres. Use the average of many measurements.
///
/// The result is in ticks. Add it to the transmit *and* receive delay
/// ([`AntennaDelay::Ticks`](crate::AntennaDelay::Ticks)) of
///
/// - both boards, if they have the same design and the same settings. That
///   splits the error evenly between them.
/// - just one board, but twice, if you trust the delays of the other one.
///
/// Calibrate with the antennas in clear view of each other, at least a few
/// wavelengths (0.5 m) apart, and angled as they will be in use. This corrects an
/// error that is the same everywhere. It cannot correct one that changes with the
/// angle or the surroundings: that only moves it somewhere else.
pub fn antenna_delay_error(measured: f32, actual: f32) -> i32 {
    // Each frame crosses one transmit and one receive delay, so when all four are
    // short by a tick, the flight seems two ticks too long.
    libm::roundf((measured - actual) / METRES_PER_TICK / 2.0) as i32
}
