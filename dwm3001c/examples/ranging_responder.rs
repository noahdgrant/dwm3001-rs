//! Answers `ranging_initiator` on another board, and works out the distance as
//! well. See that example for how it works.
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
use embassy_time::Delay;
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

const POLL: u8 = 1;
const ANSWER: u8 = 2;
const REPORT: u8 = 3;

/// From receiving the poll to sending the answer.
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
    loop {
        let poll = match radio.receive(&mut buffer, Start::Now, None).await {
            Ok(frame) => frame,
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad frame: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("receive failed: {}", error),
        };
        let &[POLL, count] = poll.payload else {
            continue;
        };

        let wanted = poll.received_at + REPLY_TIME;
        let reply = radio.send_time(wanted).since(poll.received_at);
        let mut answer = [0; 10];
        answer[0] = ANSWER;
        answer[1] = count;
        answer[2..].copy_from_slice(&reply.get().to_le_bytes());
        let (answer_sent, report) = match radio
            .transmit_then_receive(&answer, Start::At(wanted), &mut buffer, Some(TIMEOUT))
            .await
        {
            Ok(result) => result,
            Err(Error::StartPassed) => {
                defmt::warn!("answer was too late");
                continue;
            }
            Err(Error::Timeout) => {
                defmt::warn!("no report");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad frame: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("answer failed: {}", error),
        };
        let &[REPORT, c, ref times @ ..] = report.payload else {
            continue;
        };
        let Ok(times): Result<[u8; 16], _> = times.try_into() else {
            continue;
        };
        if c != count {
            continue;
        }

        let times = u128::from_le_bytes(times);
        let their_round = Ticks::new(times as u64);
        let their_reply = Ticks::new((times >> 64) as u64);
        let round = report.received_at.since(answer_sent);
        let distance = ranging::double_sided(their_round, reply, round, their_reply);
        defmt::info!("{} m", distance);
    }
}
