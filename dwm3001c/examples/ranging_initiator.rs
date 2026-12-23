//! Measures the distance to another board, ten times a second. Run
//! `ranging_responder` on the other board.
//!
//! Each measurement takes three frames:
//!
//! 1. This board sends a poll.
//! 2. The responder sends an answer, with the time it took to reply. That is
//!    enough for this board to work out the distance.
//! 3. This board sends a report with its own times, so that the responder can
//!    work out the distance too, without relying on the clock offset.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use core::time::Duration;

use defmt_rtt as _;
use dw3110::{Config, Dw3110, Error, Start, Ticks, ranging};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

const POLL: u8 = 1;
const ANSWER: u8 = 2;
const REPORT: u8 = 3;

/// From receiving the answer to sending the report.
const REPLY_TIME: Ticks = Ticks::from_micros(1000);
const TIMEOUT: Duration = Duration::from_millis(5);

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio.init(Config::default()).await.expect("init failed");
    defmt::info!("DW3110 ready");

    let mut buffer = [0; 125];
    for count in (0..=u8::MAX).cycle() {
        Timer::after_millis(100).await;

        let poll = [POLL, count];
        let (poll_sent, answer) = match radio
            .transmit_then_receive(&poll, Start::Now, &mut buffer, Some(TIMEOUT))
            .await
        {
            Ok(result) => result,
            Err(Error::Timeout) => {
                defmt::warn!("no answer");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad frame: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("poll failed: {}", error),
        };
        let &[ANSWER, c, ref reply @ ..] = answer.payload else {
            continue;
        };
        let Ok(reply) = reply.try_into().map(u64::from_le_bytes) else {
            continue;
        };
        if c != count {
            continue;
        }

        let round = answer.received_at.since(poll_sent);
        let offset = answer.clock_offset;
        let distance = ranging::single_sided(round, Ticks::new(reply), offset);

        let wanted = answer.received_at + REPLY_TIME;
        let own_reply = radio.send_time(wanted).since(answer.received_at);
        let mut report = [0; 18];
        report[0] = REPORT;
        report[1] = count;
        report[2..10].copy_from_slice(&round.get().to_le_bytes());
        report[10..].copy_from_slice(&own_reply.get().to_le_bytes());
        match radio.transmit(&report, Start::At(wanted)).await {
            Ok(_) => {}
            Err(Error::StartPassed) => defmt::warn!("report was too late"),
            Err(error) => defmt::panic!("report failed: {}", error),
        }

        defmt::info!("{} m, clock offset {} ppm", distance, offset.ppm());
    }
}
