//! Checks how long frames take.

use std::time::Duration;

use dw3110::{Config, DataRate, PreambleLength, Sfd, StsLength, Ticks};

/// How long the DW3110 of a DWM3001CDK took from the command to send until its
/// interrupt, in cycles of a 64 MHz clock.
#[test]
fn agrees_with_the_chip() {
    // The chip needs this long to start sending, and to report the end.
    const OVERHEAD: f64 = 1439.0;

    let d = Config::default();
    let measured = [
        (d, 0, 8032),
        (d, 10, 8688),
        (d, 39, 10592),
        (d, 40, 11052),
        (d, 125, 17420),
        (d, 1021, 84504),
        (
            Config {
                preamble_length: PreambleLength::Symbols128,
                ..d
            },
            0,
            12200,
        ),
        (
            Config {
                preamble_length: PreambleLength::Symbols1024,
                ..d
            },
            0,
            70556,
        ),
        (
            Config {
                preamble_length: PreambleLength::Symbols4096,
                ..d
            },
            0,
            270632,
        ),
        (
            Config {
                sfd: Sfd::Decawave16,
                ..d
            },
            0,
            8552,
        ),
        (
            Config {
                fast_header: true,
                ..d
            },
            0,
            6828,
        ),
        (
            Config {
                fast_header: true,
                ..d
            },
            125,
            16212,
        ),
        (
            Config {
                data_rate: DataRate::Kbps850,
                ..d
            },
            0,
            11708,
        ),
        (
            Config {
                data_rate: DataRate::Kbps850,
                ..d
            },
            10,
            16960,
        ),
        (
            Config {
                data_rate: DataRate::Kbps850,
                ..d
            },
            39,
            32188,
        ),
        (
            Config {
                data_rate: DataRate::Kbps850,
                ..d
            },
            40,
            35864,
        ),
        (
            Config {
                data_rate: DataRate::Kbps850,
                ..d
            },
            1021,
            623492,
        ),
        (
            Config {
                sts: Some(StsLength::Units32),
                ..d
            },
            0,
            10264,
        ),
        (
            Config {
                sts: Some(StsLength::Units64),
                ..d
            },
            0,
            12364,
        ),
        (
            Config {
                sts: Some(StsLength::Units256),
                ..d
            },
            0,
            24968,
        ),
        (
            Config {
                sts: Some(StsLength::Units1024),
                ..d
            },
            0,
            75380,
        ),
    ];
    for (config, payload, cycles) in measured {
        let ticks = config.frame_time(payload).get() as f64;
        let expected = ticks / 63_897.6 * 64.0 + OVERHEAD;
        // The chip's clock is not exactly as fast as the processor's.
        let tolerance = 5.0 + expected * 20e-6;
        assert!(
            (expected - f64::from(cycles)).abs() < tolerance,
            "{config:?}, {payload} bytes: {expected} instead of {cycles}"
        );
    }
}

#[test]
fn preamble_time_is_part_of_it() {
    let config = Config {
        preamble_length: PreambleLength::Symbols128,
        ..Config::default()
    };
    // 136 symbols of 1017.63 ns (DW3000 User Manual, table 9).
    let nanos = Duration::from(config.preamble_time()).as_nanos();
    assert_eq!(nanos, 138_398);
}

#[test]
fn ticks_to_duration() {
    assert_eq!(Duration::from(Ticks::new(0)), Duration::ZERO);
    assert_eq!(Duration::from(Ticks::new(1)), Duration::from_nanos(1));
    let micros = Duration::from(Ticks::from_micros(1_000_000));
    assert_eq!(micros, Duration::from_secs(1));
    // The whole range fits.
    assert_eq!(Duration::from(Ticks::new(u64::MAX)).as_secs(), 288_692_283);
}
