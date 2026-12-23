//! Lets another board measure its distance to this one, in a way that an attacker
//! cannot shorten. Run `secure_ranging_responder` on the other board, which is the
//! one that works out the distance: think of this board as the key, and the other
//! as the lock.
//!
//! See `common/secure.rs` for how it works.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "common/secret.rs"]
mod secret;
#[path = "common/secure.rs"]
mod secure;

use defmt_rtt as _;
use dw3110::Dw3110;
use dwm3001c::embassy_nrf::rng::{self, Rng};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;
use secret::SECRET;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
    RNG => rng::InterruptHandler<peripherals::RNG>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut rng = Rng::new(module.ble.rng, Irqs);
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio
        .init(secure::radio_config())
        .await
        .expect("init failed");
    defmt::info!("DW3110 ready");

    let mut own = [0; 16];
    loop {
        Timer::after_millis(100).await;
        rng.fill_bytes(&mut own).await;
        match secure::initiate(&mut radio, &SECRET, &own).await {
            Ok(()) => defmt::info!("measured"),
            Err(problem) => defmt::warn!("{}", problem),
        }
    }
}
