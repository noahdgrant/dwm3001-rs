//! What the Bluetooth examples share: Nordic's controller, and the settings that it
//! needs.
// Each example uses only a part of this.
#![allow(dead_code)]

use dwm3001cdk::BleResources;
use embassy_executor::Spawner;
use embassy_nrf::config::{Config, HfclkSource};
use embassy_nrf::interrupt::{self, InterruptExt, Priority};
use embassy_nrf::mode::Async;
use embassy_nrf::rng::{self, Rng};
use embassy_nrf::{bind_interrupts, pac, peripherals};
use nrf_mpsl::{MultiprotocolServiceLayer, raw};
use nrf_sdc::SoftdeviceController;
use rand_chacha::ChaCha12Rng;
use rand_chacha::rand_core::SeedableRng;
use static_cell::StaticCell;
use trouble_host::prelude::*;

bind_interrupts!(struct Irqs {
    RNG => rng::InterruptHandler<peripherals::RNG>;
    EGU0_SWI0 => nrf_mpsl::LowPrioInterruptHandler;
    CLOCK_POWER => nrf_mpsl::ClockInterruptHandler;
    RADIO => nrf_mpsl::HighPrioInterruptHandler;
    TIMER0 => nrf_mpsl::HighPrioInterruptHandler;
    RTC0 => nrf_mpsl::HighPrioInterruptHandler;
});

/// The nRF52833 configuration for a program that uses Bluetooth.
pub fn config() -> Config {
    let mut config = dwm3001cdk::config();
    // The Bluetooth controller starts and stops the high-frequency crystal itself, and
    // needs the highest interrupt priorities.
    config.hfclk_source = HfclkSource::Internal;
    config.gpiote_interrupt_priority = Priority::P2;
    config.time_interrupt_priority = Priority::P2;
    // The UWB transceiver's bus.
    interrupt::SPIM3.set_priority(Priority::P2);
    config
}

#[embassy_executor::task]
async fn mpsl_task(mpsl: &'static MultiprotocolServiceLayer<'static>) -> ! {
    mpsl.run().await
}

/// Starts Nordic's Bluetooth controller. It logs how much `memory` the
/// `features` need.
///
/// The controller keeps the hardware random number generator, so this also returns
/// another generator that starts from it.
pub fn controller<const N: usize>(
    spawner: Spawner,
    ble: BleResources,
    features: impl FnOnce(nrf_sdc::Builder) -> Result<nrf_sdc::Builder, nrf_sdc::Error>,
    memory: &'static mut nrf_sdc::Mem<N>,
) -> (SoftdeviceController<'static>, ChaCha12Rng) {
    static MPSL: StaticCell<MultiprotocolServiceLayer<'static>> = StaticCell::new();
    static RNG: StaticCell<Rng<'static, Async>> = StaticCell::new();

    let clock = raw::mpsl_clock_lfclk_cfg_t {
        source: raw::MPSL_CLOCK_LF_SRC_XTAL as u8,
        rc_ctiv: 0,
        rc_temp_ctiv: 0,
        accuracy_ppm: raw::MPSL_DEFAULT_CLOCK_ACCURACY_PPM as u16,
        skip_wait_lfclk_started: false,
    };
    let mpsl = MPSL.init(
        MultiprotocolServiceLayer::new(
            nrf_mpsl::Peripherals::new(
                ble.rtc0,
                ble.timer0,
                ble.temp,
                ble.ppi_ch19,
                ble.ppi_ch30,
                ble.ppi_ch31,
            ),
            Irqs,
            clock,
        )
        .unwrap(),
    );
    spawner.spawn(mpsl_task(mpsl).unwrap());

    let peripherals = nrf_sdc::Peripherals::new(
        ble.ppi_ch17,
        ble.ppi_ch18,
        ble.ppi_ch20,
        ble.ppi_ch21,
        ble.ppi_ch22,
        ble.ppi_ch23,
        ble.ppi_ch24,
        ble.ppi_ch25,
        ble.ppi_ch26,
        ble.ppi_ch27,
        ble.ppi_ch28,
        ble.ppi_ch29,
    );
    let rng = RNG.init(Rng::new(ble.rng, Irqs));
    let mut seed = [0; 32];
    rng.blocking_fill_bytes(&mut seed);

    // This works only once the `MultiprotocolServiceLayer` runs.
    let builder = features(nrf_sdc::Builder::new().unwrap()).unwrap();
    let controller = builder.build(peripherals, rng, mpsl, memory).unwrap();
    (controller, ChaCha12Rng::from_seed(seed))
}

/// The chip's own static random address.
pub fn address() -> Address {
    let low = pac::FICR.deviceaddr(0).read().to_le_bytes();
    let high = pac::FICR.deviceaddr(1).read().to_le_bytes();
    // The two top bits of a static random address are set.
    Address::random([low[0], low[1], low[2], low[3], high[0], high[1] | 0xc0])
}

/// The address of `secure_lock`, for `secure_key` to connect to. Real products look
/// for the service that a lock advertises instead.
pub fn lock_address() -> Address {
    Address::random([0x01, 0x30, 0x4d, 0x57, 0x44, 0xc0])
}
