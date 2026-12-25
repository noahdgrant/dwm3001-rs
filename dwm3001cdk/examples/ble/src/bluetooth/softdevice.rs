//! Nordic's SoftDevice Controller. It is a closed binary with its own licence.

use dwm3001cdk::BleResources;
use embassy_executor::Spawner;
use embassy_nrf::mode::Async;
use embassy_nrf::rng::{self, Rng};
use embassy_nrf::{bind_interrupts, peripherals};
use nrf_mpsl::{MultiprotocolServiceLayer, raw};
use nrf_sdc::SoftdeviceController;
use rand_chacha::ChaCha12Rng;
use rand_chacha::rand_core::SeedableRng;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    RNG => rng::InterruptHandler<peripherals::RNG>;
    EGU0_SWI0 => nrf_mpsl::LowPrioInterruptHandler;
    CLOCK_POWER => nrf_mpsl::ClockInterruptHandler;
    RADIO => nrf_mpsl::HighPrioInterruptHandler;
    TIMER0 => nrf_mpsl::HighPrioInterruptHandler;
    RTC0 => nrf_mpsl::HighPrioInterruptHandler;
});

type BleController = SoftdeviceController<'static>;

/// Starts the controller for an example that advertises and accepts one connection.
///
/// The controller keeps the hardware random number generator, so this also returns
/// another generator that starts from it.
pub fn peripheral(spawner: Spawner, ble: BleResources) -> (BleController, ChaCha12Rng) {
    static MEMORY: StaticCell<nrf_sdc::Mem<1904>> = StaticCell::new();
    let features = |builder: nrf_sdc::Builder| {
        builder
            .support_adv()
            .support_peripheral()
            .peripheral_count(1)
    };
    controller(spawner, ble, features, MEMORY.init(nrf_sdc::Mem::new()))
}

/// Like [`peripheral`], for an example that makes one connection itself.
pub fn central(spawner: Spawner, ble: BleResources) -> (BleController, ChaCha12Rng) {
    static MEMORY: StaticCell<nrf_sdc::Mem<2136>> = StaticCell::new();
    let features =
        |builder: nrf_sdc::Builder| builder.support_scan().support_central().central_count(1);
    controller(spawner, ble, features, MEMORY.init(nrf_sdc::Mem::new()))
}

#[embassy_executor::task]
async fn mpsl_task(mpsl: &'static MultiprotocolServiceLayer<'static>) -> ! {
    mpsl.run().await
}

/// The controller logs how much `memory` the `features` need.
fn controller<const N: usize>(
    spawner: Spawner,
    ble: BleResources,
    features: impl FnOnce(nrf_sdc::Builder) -> Result<nrf_sdc::Builder, nrf_sdc::Error>,
    memory: &'static mut nrf_sdc::Mem<N>,
) -> (BleController, ChaCha12Rng) {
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
