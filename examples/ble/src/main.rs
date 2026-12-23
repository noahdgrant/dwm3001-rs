//! Advertises as "DWM3001CDK" over Bluetooth LE and accepts connections.
//!
//! D10 lights while a central is connected.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dwm3001cdk::{BleResources, Dwm3001cdk, Led};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_nrf::config::HfclkSource;
use embassy_nrf::interrupt::Priority;
use embassy_nrf::mode::Async;
use embassy_nrf::rng::{self, Rng};
use embassy_nrf::{bind_interrupts, pac, peripherals};
use nrf_mpsl::{MultiprotocolServiceLayer, raw};
use nrf_sdc::SoftdeviceController;
use panic_probe as _;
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

const NAME: &[u8] = b"DWM3001CDK";

#[embassy_executor::task]
async fn mpsl_task(mpsl: &'static MultiprotocolServiceLayer<'static>) -> ! {
    mpsl.run().await
}

/// Starts Nordic's Bluetooth controller, as a peripheral with one connection.
fn controller(spawner: Spawner, ble: BleResources) -> SoftdeviceController<'static> {
    static MPSL: StaticCell<MultiprotocolServiceLayer<'static>> = StaticCell::new();
    static RNG: StaticCell<Rng<'static, Async>> = StaticCell::new();
    // The controller says at start-up how much this configuration needs.
    static MEMORY: StaticCell<nrf_sdc::Mem<1496>> = StaticCell::new();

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
    nrf_sdc::Builder::new()
        .unwrap()
        .support_adv()
        .support_peripheral()
        .peripheral_count(1)
        .unwrap()
        .build(
            peripherals,
            RNG.init(Rng::new(ble.rng, Irqs)),
            mpsl,
            MEMORY.init(nrf_sdc::Mem::new()),
        )
        .unwrap()
}

/// The chip's own static random address.
fn address() -> Address {
    let low = pac::FICR.deviceaddr(0).read().to_le_bytes();
    let high = pac::FICR.deviceaddr(1).read().to_le_bytes();
    // The two top bits of a static random address are set.
    Address::random([low[0], low[1], low[2], low[3], high[0], high[1] | 0xc0])
}

async fn advertise<C: Controller>(
    mut peripheral: Peripheral<'_, C, DefaultPacketPool>,
    mut led: Led,
) {
    let mut data = [0; 31];
    let len = AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::CompleteLocalName(NAME),
        ],
        &mut data,
    )
    .unwrap();

    loop {
        let advertiser = peripheral
            .advertise(
                &Default::default(),
                Advertisement::ConnectableScannableUndirected {
                    adv_data: &data[..len],
                    scan_data: &[],
                },
            )
            .await
            .unwrap();
        defmt::info!("advertising");

        let Ok(connection) = advertiser.accept().await else {
            continue;
        };
        led.on();
        defmt::info!("connected");
        loop {
            if let ConnectionEvent::Disconnected { reason } = connection.next().await {
                defmt::info!("disconnected: {}", reason);
                break;
            }
        }
        led.off();
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let mut config = dwm3001cdk::config();
    // The Bluetooth controller starts and stops the high-frequency crystal itself, and
    // needs the highest interrupt priorities.
    config.hfclk_source = HfclkSource::Internal;
    config.gpiote_interrupt_priority = Priority::P2;
    config.time_interrupt_priority = Priority::P2;
    let board = Dwm3001cdk::new(config);

    let controller = controller(spawner, board.ble);

    static RESOURCES: StaticCell<HostResources<DefaultPacketPool, 1, 2>> = StaticCell::new();
    let stack = trouble_host::new(controller, RESOURCES.init(HostResources::new()))
        .set_random_address(address())
        .build();
    let peripheral = stack.peripheral();
    let mut runner = stack.runner();

    join(
        async { runner.run().await.unwrap() },
        advertise(peripheral, board.leds.d10),
    )
    .await;
}
