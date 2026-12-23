//! Clock and distance arithmetic.

use dw3110::ranging::{antenna_delay_error, double_sided, single_sided};
use dw3110::{ClockOffset, Instant, Ticks};

/// Ticks per second.
const RATE: f64 = 63_897_600_000.0;
const LIGHT_IN_AIR: f64 = 299_702_547.0;

/// How many ticks a clock that is `ppm` fast counts in `seconds`.
fn count(seconds: f64, ppm: f64) -> Ticks {
    Ticks::new((seconds * RATE * (1.0 + ppm * 1e-6)).round() as u64)
}

#[test]
fn instants_wrap_around() {
    let before = Instant::from_ticks((1 << 40) - 10);
    let after = before + Ticks::new(30);
    assert_eq!(after.ticks(), 20);
    assert_eq!(after.since(before), Ticks::new(30));
    assert_eq!(after - Ticks::new(30), before);
}

#[test]
fn ticks_from_micros() {
    assert_eq!(Ticks::from_micros(10).get(), 638_976);
    // The largest input does not overflow.
    assert_eq!(Ticks::from_micros(u32::MAX).get(), 274_438_102_228_992);
}

#[test]
fn clock_offset_in_ppm() {
    assert!((ClockOffset::from_raw(671).ppm() - 10.0).abs() < 0.01);
}

#[test]
fn single_sided_distance() {
    for metres in [0.0, 0.3, 10.0, 300.0] {
        for ppm in [-20.0, 0.0, 20.0] {
            let flight = metres / LIGHT_IN_AIR;
            let reply = 1e-3;
            let round = count(reply + 2.0 * flight, 0.0);
            let offset = ClockOffset::from_raw((ppm * 1e-6 * (1 << 26) as f64).round() as i16);
            let distance = single_sided(round, count(reply, ppm), offset);
            // The offset comes in steps of 0.015 ppm, which is 2 mm for 1 ms.
            let error = f64::from(distance) - metres;
            assert!(error.abs() < 0.01, "{metres} m, {ppm} ppm: {distance}");
        }
    }
}

#[test]
fn double_sided_distance() {
    for metres in [0.0, 0.3, 10.0, 300.0] {
        for ppm in [-20.0, 0.0, 20.0] {
            let flight = metres / LIGHT_IN_AIR;
            // The replies take different times, on purpose.
            let (reply_b, reply_a) = (1e-3, 3e-3);
            let distance = double_sided(
                count(reply_b + 2.0 * flight, ppm),
                count(reply_b, 0.0),
                count(reply_a + 2.0 * flight, 0.0),
                count(reply_a, ppm),
            );
            let error = f64::from(distance) - metres;
            assert!(error.abs() < 0.02, "{metres} m, {ppm} ppm: {distance}");
        }
    }
}

#[test]
fn nonsense_does_not_panic() {
    let zero = Ticks::new(0);
    let huge = Instant::from_ticks(u64::MAX).since(Instant::from_ticks(0));
    assert_eq!(double_sided(zero, zero, zero, zero), 0.0);
    assert!(double_sided(huge, huge, huge, huge).is_finite());
    assert!(single_sided(huge, zero, ClockOffset::from_raw(i16::MIN)).is_finite());
    assert!(single_sided(zero, huge, ClockOffset::from_raw(i16::MIN)).is_finite());
}

/// The distance that two boards measure if each of their four antenna delays is
/// set `missing` ticks too low.
fn measured(metres: f64, missing: i64) -> f32 {
    // Each board sees its frames leave too early and arrive too late.
    let late = 2 * missing as u64;
    let flight = (metres / LIGHT_IN_AIR * RATE).round() as u64;
    let reply = 1_000_000;
    let round = Ticks::new(reply + 2 * flight + late);
    let seen_reply = Ticks::new(reply.wrapping_sub(late));
    double_sided(round, seen_reply, round, seen_reply)
}

#[test]
fn antenna_delay_error_finds_what_is_missing() {
    for missing in [0, 1, 7, 100, 16_000] {
        assert_eq!(
            antenna_delay_error(measured(1.5, missing), 1.5),
            missing as i32
        );
    }
    assert_eq!(antenna_delay_error(1.0, 1.1), -11);
}
