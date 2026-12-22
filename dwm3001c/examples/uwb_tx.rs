//! Sends a UWB frame every half second. Run `uwb_rx` on a second board.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3000_ng::DW3000;
use dw3000_ng::hl::SendTime;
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
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M4);
    uwb.reset.reset().await;

    let radio_config = dw3000_ng::Config::default();
    let radio = DW3000::new(uwb.spi).init().await.expect("init failed");
    let mut radio = radio
        .config(radio_config, Delay)
        .await
        .expect("config failed");
    defmt::info!("DW3110 ready");

    for count in 0u32.. {
        let mut sending = radio
            .send_raw(&count.to_le_bytes(), SendTime::Now, &radio_config)
            .await
            .expect("send failed");
        loop {
            match sending.s_wait().await {
                Ok(_) => break,
                Err(nb::Error::WouldBlock) => Timer::after_micros(100).await,
                Err(nb::Error::Other(_)) => panic!("send failed"),
            }
        }
        let Ok(ready) = sending.finish_sending().await else {
            panic!("could not finish sending");
        };
        radio = ready;

        defmt::info!("sent {}", count);
        Timer::after_millis(500).await;
    }
}
