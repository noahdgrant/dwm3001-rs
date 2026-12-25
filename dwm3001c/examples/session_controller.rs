//! Measures the distance to another board five times a second, in the style of FiRa. Run
//! `session_controlee` on the other board, or `RESPF` in Qorvo's CLI firmware. You can start
//! either one first.
//!
//! After each round, both boards log the distance or what failed, and how much time they had
//! left before each step. See `common/session.rs` for how a round works.
//!
//! This is **not secure**: anyone can record a session and replay it.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "common/ecb.rs"]
mod ecb;
#[path = "common/session.rs"]
mod session;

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
use uwb_session::{Controller, Limits, Step};

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    let mut aes = Ecb::new(module.ble);
    let settings = session::session(&mut aes).radio_settings();
    let mut driver = Driver::new(radio, settings).await;

    let session = session::session(&mut aes);
    let start = driver.soon().await;
    let mut controller = Controller::new(session, Limits::default(), start);
    loop {
        let step = controller.step();
        if let Step::Finished(end) = step {
            driver.finish(end);
            return;
        }
        let round = controller.report(driver.take(step).await);
        driver.log(round);
    }
}
