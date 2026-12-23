//! Logs the UWB frames that `uwb_tx` sends from another board.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3110::{Config, Dw3110, Error, Start};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::Delay;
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

    let mut buffer = [0; 125];
    loop {
        match radio.receive(&mut buffer, Start::Now, None).await {
            Ok(frame) => defmt::info!(
                "received {=[u8]:x} at {}, clock offset {} ppm, {} dBm, first path {} dBm",
                frame.payload,
                frame.received_at,
                frame.clock_offset.ppm(),
                frame.signal.power_dbm(),
                frame.signal.first_path_dbm()
            ),
            Err(Error::BadFrame(kind)) => defmt::warn!("bad frame: {}", kind),
            Err(error) => defmt::panic!("receive failed: {}", error),
        }
    }
}
