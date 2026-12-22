//! Logs the acceleration ten times a second, on the accelerometer's interrupt.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dwm3001cdk::embassy_nrf::{bind_interrupts, peripherals, twim};
use dwm3001cdk::{Dwm3001cdk, config};
use embassy_executor::Spawner;
use lis2dh12::{Accelerometer, Lis2dh12, Mode, Odr, SlaveAddr};
use panic_probe as _;
use static_cell::ConstStaticCell;

bind_interrupts!(struct Irqs {
    TWISPI0 => twim::InterruptHandler<peripherals::TWISPI0>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    static TX_BUFFER: ConstStaticCell<[u8; 16]> = ConstStaticCell::new([0; 16]);

    let board = Dwm3001cdk::new(config());
    let mut accel = board.accel.into_accel(Irqs, TX_BUFFER.take());

    // The module ties the address pin high.
    let mut sensor = Lis2dh12::new(accel.i2c, SlaveAddr::Alternative(true)).unwrap();
    sensor.set_mode(Mode::HighResolution).unwrap();
    sensor.set_bdu(true).unwrap();
    sensor.enable_axis((true, true, true)).unwrap();
    sensor.enable_i1_zyxda(true).unwrap();
    sensor.set_odr(Odr::Hz10).unwrap();

    loop {
        // The line stays high until the sample is read.
        accel.int1.wait_for_high().await;
        let g = sensor.accel_norm().unwrap();
        defmt::info!("x {} y {} z {}", g.x, g.y, g.z);
    }
}
