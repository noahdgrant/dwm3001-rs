//! Advertises as "DWM3001CDK" over Bluetooth LE and accepts connections.
//!
//! D10 lights while a central is connected.
#![no_std]
#![no_main]

mod bluetooth;

use defmt_rtt as _;
use dwm3001cdk::{Dwm3001cdk, Led};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use panic_probe as _;
use static_cell::StaticCell;
use trouble_host::prelude::*;

const NAME: &[u8] = b"DWM3001CDK";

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
    let board = Dwm3001cdk::new(bluetooth::config());

    let features = |builder: nrf_sdc::Builder| {
        builder
            .support_adv()
            .support_peripheral()
            .peripheral_count(1)
    };
    static MEMORY: StaticCell<nrf_sdc::Mem<1904>> = StaticCell::new();
    let memory = MEMORY.init(nrf_sdc::Mem::new());
    let (controller, _) = bluetooth::controller(spawner, board.ble, features, memory);

    static RESOURCES: StaticCell<HostResources<DefaultPacketPool, 1, 2>> = StaticCell::new();
    let stack = trouble_host::new(controller, RESOURCES.init(HostResources::new()))
        .set_random_address(bluetooth::address())
        .build();
    let peripheral = stack.peripheral();
    let mut runner = stack.runner();

    join(
        async { runner.run().await.unwrap() },
        advertise(peripheral, board.leds.d10),
    )
    .await;
}
