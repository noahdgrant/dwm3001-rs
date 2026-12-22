//! Logs the UWB frames that `uwb_tx` sends from another board.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3000_ng::DW3000;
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

    let mut buffer = [0; 127];
    loop {
        let mut receiving = radio.receive(radio_config).await.expect("receive failed");
        loop {
            match receiving.r_wait_buf(&mut buffer).await {
                Ok((len, _, _)) => {
                    defmt::info!("received {=[u8]:x}", buffer[..len]);
                    break;
                }
                Err(nb::Error::WouldBlock) => Timer::after_micros(100).await,
                Err(nb::Error::Other(_)) => {
                    defmt::warn!("bad frame");
                    // The driver only clears the flags of good frames, and an old
                    // error flag would fail the next receive too.
                    receiving
                        .ll()
                        .sys_status()
                        .write(|w| {
                            w.rxphe(1)
                                .rxfce(1)
                                .rxfsl(1)
                                .rxfto(1)
                                .rxovrr(1)
                                .rxpto(1)
                                .rxsto(1)
                                .arfe(1)
                        })
                        .await
                        .expect("SPI failed");
                    break;
                }
            }
        }
        let Ok(ready) = receiving.finish_receiving().await else {
            panic!("could not finish receiving");
        };
        radio = ready;
    }
}
