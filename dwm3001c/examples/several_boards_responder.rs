//! Answers `several_boards_initiator`. Give each board its own address when you build
//! this:
//!
//! ```sh
//! ADDRESS=3 cargo run --release -p dwm3001c --example several_boards_responder
//! ```
//!
//! The chip ignores polls for the other boards, so they do not even wake the
//! processor.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3110::{Address, Config, Dw3110, Error, Header, Start, Ticks};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::Delay;
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

const NETWORK: u16 = 0x1234;
/// Used without `ADDRESS`.
const DEFAULT_ADDRESS: u16 = 2;

/// From receiving the poll to sending the answer.
const REPLY_TIME: Ticks = Ticks::from_micros(1000);

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let own = Address {
        network: NETWORK,
        device: option_env!("ADDRESS").map_or(DEFAULT_ADDRESS, |address| {
            address.parse().expect("ADDRESS is not a number")
        }),
    };

    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    let config = Config {
        address: Some(own),
        ..Config::default()
    };
    radio.init(config).await.expect("init failed");
    defmt::info!("DW3110 ready, this is board {}", own.device);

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
        // A poll is just a header.
        let Some((header, [])) = Header::parse(poll.payload) else {
            continue;
        };
        if header.to != own.device {
            // For everyone. If all boards answered at once, none would get through.
            continue;
        }

        let wanted = poll.received_at + REPLY_TIME;
        let reply = radio.send_time(wanted).since(poll.received_at);
        let answer_header = Header {
            to: header.from,
            from: own.device,
            ..header
        };
        let mut answer = [0; Header::LENGTH + 8];
        answer[..Header::LENGTH].copy_from_slice(&answer_header.to_bytes());
        answer[Header::LENGTH..].copy_from_slice(&reply.get().to_le_bytes());
        match radio.transmit(&answer, Start::At(wanted)).await {
            Ok(_) => defmt::info!("answered board {}", header.from),
            Err(Error::StartPassed) => defmt::warn!("answer was too late"),
            Err(error) => defmt::panic!("answer failed: {}", error),
        }
    }
}
