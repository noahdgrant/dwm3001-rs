//! Answers `session_controller` on another board, or `INITF` in Qorvo's CLI firmware, so that
//! both know the distance. You can start either one first.
//!
//! After each round, both boards log the distance or what failed, and how much time they had
//! left before each step. See `common/session.rs` for how a round works.
//!
//! This is **not secure**: anyone can record a session and replay it.
//!
//! It uses only the module, so it runs on any board that has one.
//!
//! While it searches, it can hear the middle of a round. A few bad or ignored frames are
//! normal then.
#![no_std]
#![no_main]

#[path = "common/ecb.rs"]
mod ecb;
#[path = "common/session.rs"]
mod session;

use core::num::NonZeroU32;

use defmt_rtt as _;
use dw3110::Dw3110;
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use ecb::Ecb;
use embassy_executor::Spawner;
use embassy_time::Delay;
use panic_probe as _;
use session::Driver;
use uwb_session::{Controlee, Step};

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

/// After this many failed rounds in a row, start again: 10 seconds.
const FAILED_ROUNDS: NonZeroU32 = NonZeroU32::new(50).unwrap();

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    let mut aes = Ecb::new(module.ble);
    let settings = session::session(&mut aes).radio_settings();
    let mut driver = Driver::new(radio, settings).await;

    loop {
        let mut controlee = Controlee::new(session::session(&mut aes), Some(FAILED_ROUNDS));
        loop {
            let step = controlee.step();
            if let Step::Finished(end) = step {
                driver.finish(end);
                break;
            }
            let round = controlee.report(driver.take(step).await);
            driver.log(round);
        }
    }
}
