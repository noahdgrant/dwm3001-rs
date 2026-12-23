//! Measures the distance to a board that runs `secure_ranging_initiator`.
//!
//! See `common/secure.rs` for how it works.
//!
//! Before you open a door because of a distance, ask for a few measurements in a
//! row that agree. An attacker who sends noise can still get lucky now and then.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "common/secret.rs"]
mod secret;
#[path = "common/secure.rs"]
mod secure;

use core::future::pending;

use defmt_rtt as _;
use dw3110::Dw3110;
use dwm3001c::embassy_nrf::rng::{self, Rng};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::Delay;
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
        rng.fill_bytes(&mut own).await;
        match secure::respond(&mut radio, &SECRET, &own, pending()).await {
            Ok(Some(distance)) => defmt::info!("{} m", distance),
            Ok(None) => {}
            Err(problem) => defmt::warn!("{}", problem),
        }
    }
}
