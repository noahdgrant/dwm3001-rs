//! Works out the antenna delay, for a board with its own case or layout. Run
//! `ranging_responder` on the other board.
//!
//! 1. Put the boards a known distance apart, 1 m or more, with a clear view of
//!    each other and angled as they will be in use.
//! 2. Set [`DISTANCE`] to the distance between the antennas in metres.
//! 3. Run this. It logs the delays to put in `Config::antenna_delay`.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use core::time::Duration;

use defmt_rtt as _;
use dw3110::{AntennaDelay, Config, Dw3110, Error, Frame, Start, Ticks, ranging};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

/// The distance between the antennas, in metres.
const DISTANCE: f32 = 1.0;

/// How many measurements to take.
const COUNT: usize = 501;
const POLL: u8 = 1;
const ANSWER: u8 = 2;
const TIMEOUT: Duration = Duration::from_millis(5);

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio.init(Config::default()).await.expect("init failed");
    let before = radio.antenna_delay();
    defmt::info!("the delay now: {}", before);

    // A macro, because the radio's type is long.
    macro_rules! measure {
        () => {{
            let mut distances = [0.0; COUNT];
            let mut count = 0;
            while count < COUNT {
                Timer::after_millis(10).await;
                let poll = [POLL, count as u8];
                let mut buffer = [0; 125];
                match radio
                    .transmit_then_receive(&poll, Start::Now, &mut buffer, Some(TIMEOUT))
                    .await
                {
                    Ok((sent_at, answer)) => {
                        let round = answer.received_at.since(sent_at);
                        if let Some(distance) = distance(round, &answer, count as u8) {
                            distances[count] = distance;
                            count += 1;
                        }
                    }
                    Err(Error::Timeout | Error::BadFrame(_)) => {}
                    Err(error) => defmt::panic!("poll failed: {}", error),
                }
            }
            summarise(&mut distances)
        }};
    }

    let measured = measure!();
    let error = ranging::antenna_delay_error(measured, DISTANCE);

    // Correct the whole error on this board, to see whether that works.
    let other_is_right = add(before, 2 * error);
    uwb.reset.reset().await;
    let config = Config {
        antenna_delay: other_is_right,
        ..Config::default()
    };
    radio.init(config).await.expect("init failed");
    let corrected = measure!();
    defmt::info!("{} m before, {} m after", measured, corrected);

    defmt::info!("if both boards are the same, use this on both:");
    defmt::info!("{}", add(before, error));
    defmt::info!("if the other board is calibrated, use this on this one:");
    defmt::info!("{}", other_is_right);
}

/// The distance according to one answer of `ranging_responder`.
fn distance(round: Ticks, answer: &Frame, count: u8) -> Option<f32> {
    let &[ANSWER, c, ref reply @ ..] = answer.payload else {
        return None;
    };
    let reply = u64::from_le_bytes(reply.try_into().ok()?);
    (c == count).then(|| ranging::single_sided(round, Ticks::new(reply), answer.clock_offset))
}

/// The median. Warns if the distances are too spread out to calibrate with.
fn summarise(distances: &mut [f32; COUNT]) -> f32 {
    distances.sort_unstable_by(f32::total_cmp);
    let spread = distances[COUNT * 9 / 10] - distances[COUNT / 10];
    if spread > 0.2 {
        defmt::warn!(
            "the distances vary by {} m: check that nothing is in the way, and turn a board",
            spread
        );
    }
    distances[COUNT / 2]
}

fn add(delay: AntennaDelay, ticks: i32) -> AntennaDelay {
    let AntennaDelay::Ticks { tx, rx } = delay else {
        defmt::unreachable!("the radio always returns ticks")
    };
    let add = |delay: u16| defmt::unwrap!(u16::try_from(i32::from(delay) + ticks));
    AntennaDelay::Ticks {
        tx: add(tx),
        rx: add(rx),
    }
}
