//! Logs how each frame came in, for plotting: directly, and as reflections. Run
//! `uwb_tx` on another board to send the frames.
//!
//! Each line has the number of a sample, one nanosecond after the last, and its
//! strength. The first path is near sample 0, and later peaks are reflections: 30 cm of
//! detour for each nanosecond.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dw3110::{Cir, CirSample, Config, Dw3110, Error, Start};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::Delay;
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

/// How many samples to show from before the first path, and altogether.
const BEFORE: usize = 8;
const SAMPLES: usize = 64;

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
            Ok(_) => {}
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad frame: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("receive failed: {}", error),
        }

        let cir = Cir::Preamble;
        let paths = radio.cir_paths(cir).await.expect("reading failed");
        let start = (paths.first as usize)
            .saturating_sub(BEFORE)
            .min(cir.len() - SAMPLES);
        let mut samples = [CirSample::default(); SAMPLES];
        let result = radio.read_cir(cir, start, &mut samples).await;
        result.expect("reading failed");

        defmt::info!("first path at {}, peak at {}", paths.first, paths.peak);
        for (number, sample) in (start..).zip(samples) {
            let after = number as i32 - paths.first as i32;
            defmt::info!("{} {}", after, sample.magnitude());
        }
    }
}
