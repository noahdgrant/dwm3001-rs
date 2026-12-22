//! Echoes what the J-Link's serial port receives, at 115200 baud.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dwm3001cdk::embassy_nrf::{bind_interrupts, peripherals, uarte};
use dwm3001cdk::{Dwm3001cdk, config};
use embassy_executor::Spawner;
use panic_probe as _;

bind_interrupts!(struct Irqs {
    UARTE0 => uarte::InterruptHandler<peripherals::UARTE0>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let board = Dwm3001cdk::new(config());
    let mut uart = board.vcom.into_uarte(board.peripherals.uarte0, Irqs);

    uart.write(b"DWM3001CDK\r\n").await.unwrap();

    let mut byte = [0];
    loop {
        match uart.read(&mut byte).await {
            Ok(()) => uart.write(&byte).await.unwrap(),
            Err(error) => defmt::warn!("read failed: {}", error),
        }
    }
}
