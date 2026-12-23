//! Measures the distance to several boards in turn. Run `several_boards_responder`
//! on the others, each with its own address.
//!
//! Every frame says who it is for, and the chips ignore the frames for others. Each
//! measurement takes two frames: a poll to one board, and its answer. See
//! `ranging_initiator` for a third frame that tells the other board the distance too.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use core::time::Duration;

use defmt_rtt as _;
use dw3110::{Address, Config, Dw3110, Error, Header, Start, Ticks, Timeout, ranging};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

const OWN: Address = Address {
    network: 0x1234,
    device: 1,
};
/// The boards to measure the distance to.
const OTHERS: [u16; 3] = [2, 3, 4];

/// The boards answer after 1 ms. When none does, stop listening right then.
const TIMEOUT: Timeout = Timeout {
    start: Some(Duration::from_millis(1)),
    frame: Some(Duration::from_millis(2)),
};

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    let config = Config {
        address: Some(OWN),
        ..Config::default()
    };
    radio.init(config).await.expect("init failed");
    defmt::info!("DW3110 ready");

    let mut buffer = [0; 125];
    for sequence in (0..=u8::MAX).cycle() {
        for other in OTHERS {
            let poll = Header {
                network: OWN.network,
                to: other,
                from: OWN.device,
                sequence,
            };
            let (poll_sent, answer) = match radio
                .transmit_then_receive(&poll.to_bytes(), Start::Now, &mut buffer, TIMEOUT)
                .await
            {
                Ok(result) => result,
                Err(Error::Timeout) => {
                    defmt::info!("board {}: no answer", other);
                    continue;
                }
                Err(Error::BadFrame(kind)) => {
                    defmt::warn!("board {}: bad frame: {}", other, kind);
                    continue;
                }
                Err(error) => defmt::panic!("poll failed: {}", error),
            };

            // The chip checked who the answer is for, but not who it is from.
            let Some((header, reply)) = Header::parse(answer.payload) else {
                continue;
            };
            let Ok(reply) = reply.try_into().map(u64::from_le_bytes) else {
                continue;
            };
            if header.from != other || header.sequence != sequence {
                continue;
            }

            let round = answer.received_at.since(poll_sent);
            let distance = ranging::single_sided(round, Ticks::new(reply), answer.clock_offset);
            defmt::info!("board {}: {} m", other, distance);
        }
        Timer::after_millis(500).await;
    }
}
