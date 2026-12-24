//! Finds the crystal trim that makes this board's clock run as fast as another
//! board's. Run `uwb_tx` on the other board.
//!
//! Give the trim that it logs to `set_crystal_trim` after each `init`. The match is good
//! to about 0.3 ppm, until the temperature of one of the boards changes.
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

/// How much one step of the trim changes the clock.
const PPM_PER_STEP: f32 = 0.6;
/// How many frames to average.
const FRAMES: u8 = 4;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio.init(Config::default()).await.expect("init failed");
    defmt::info!("the factory's trim is {}", radio.crystal_trim());

    let mut buffer = [0; 125];
    loop {
        let mut sum = 0.0;
        let mut frames = 0;
        while frames < FRAMES {
            match radio.receive(&mut buffer, Start::Now, None).await {
                Ok(frame) => {
                    sum += frame.clock_offset.ppm();
                    frames += 1;
                }
                Err(Error::BadFrame(kind)) => defmt::warn!("bad frame: {}", kind),
                Err(error) => defmt::panic!("receive failed: {}", error),
            }
        }
        let offset = sum / f32::from(FRAMES);

        let trim = radio.crystal_trim();
        // A higher trim makes this clock slower, so the other one seems faster.
        let half_step = if offset > 0.0 { -0.5 } else { 0.5 };
        let steps = (half_step - offset / PPM_PER_STEP) as i16;
        let better = (i16::from(trim) + steps).clamp(0, 63) as u8;
        defmt::info!("with trim {}, the offset is {} ppm", trim, offset);
        if better == trim {
            defmt::info!("the best trim is {}", trim);
        }
        radio.set_crystal_trim(better).await.expect("trim failed");
    }
}
