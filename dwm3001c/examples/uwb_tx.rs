//! Sends a UWB frame every second. Run `uwb_rx` on another board to receive it.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3110::{Config, Dw3110, Start};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio.init(Config::default()).await.expect("init failed");
    defmt::info!("DW3110 ready");

    let mut count: u32 = 0;
    loop {
        let sent_at = radio.transmit(&count.to_le_bytes(), Start::Now).await;
        defmt::info!("sent {}: {}", count, sent_at.expect("transmit failed"));
        count += 1;
        Timer::after_secs(1).await;
    }
}
