//! Measures the distance to a board that runs `secure_key`, with a secret that the
//! two share over Bluetooth LE. A lock would open when the key is close enough.
//!
//! 1. This board advertises, and the key connects.
//! 2. They pair, which encrypts the connection.
//! 3. The key reads a new random secret from this board. Only an encrypted
//!    connection can read it.
//! 4. With that secret, this board measures the distance over and over with UWB. See
//!    `common/secure.rs` in the examples of `dwm3001c` for how.
//!
//! **This accepts any key.** The boards have no display or keyboard, so they pair
//! without checking who the other one is ("Just Works"). That keeps out someone who
//! listens, but not someone who gets in between the two while they pair, or who
//! simply comes with a key of their own. A real lock pairs once, in a place that you
//! trust, stores the bond in flash, and then turns down everyone else.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "../bluetooth.rs"]
mod bluetooth;
#[path = "../../../../../dwm3001c/examples/common/secure.rs"]
mod secure;

use defmt_rtt as _;
use dw3110::Dw3110;
use dwm3001cdk::dwm3001c::{Dwm3001c, uwb::Frequency};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_nrf::{bind_interrupts, peripherals, spim};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::Delay;
use panic_probe as _;
use rand_chacha::rand_core::RngCore;
use static_cell::StaticCell;
use trouble_host::prelude::*;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

#[gatt_server]
struct Server {
    ranging: RangingService,
}

#[gatt_service(uuid = "5d1a7f1e-3c1b-4b0e-9a56-2f1f0c6d3001")]
struct RangingService {
    #[characteristic(
        uuid = "5d1a7f1e-3c1b-4b0e-9a56-2f1f0c6d3002",
        read,
        permissions(encrypted)
    )]
    secret: [u8; 16],
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let module = Dwm3001c::new(bluetooth::config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio
        .init(secure::radio_config())
        .await
        .expect("init failed");

    let features = |builder: nrf_sdc::Builder| {
        builder
            .support_adv()
            .support_peripheral()
            .peripheral_count(1)
    };
    static MEMORY: StaticCell<nrf_sdc::Mem<1904>> = StaticCell::new();
    let memory = MEMORY.init(nrf_sdc::Mem::new());
    let (controller, mut rng) = bluetooth::controller(spawner, module.ble, features, memory);

    static RESOURCES: StaticCell<HostResources<DefaultPacketPool, 1, 2>> = StaticCell::new();
    let stack = trouble_host::new(controller, RESOURCES.init(HostResources::new()))
        .set_random_address(bluetooth::lock_address())
        .build();
    let mut peripheral = stack.peripheral();
    let mut runner = stack.runner();
    let server = Server::new_with_config(GapConfig::default("Secure lock")).unwrap();

    let lock = async {
        loop {
            // A new secret for every connection, before anyone can read it.
            let mut secret = [0; 16];
            rng.fill_bytes(&mut secret);
            server.set(&server.ranging.secret, &secret).unwrap();

            let Some(connection) = advertise(&mut peripheral, &server).await else {
                continue;
            };
            defmt::info!("connected");

            // Do not drop the ranging when the connection ends: that could cut off
            // an SPI transfer. Tell it to stop instead.
            let gone = Signal::<NoopRawMutex, ()>::new();
            let events = async {
                serve(&connection).await;
                gone.signal(());
            };
            let ranging = async {
                while !gone.signaled() {
                    let mut own = [0; 16];
                    rng.fill_bytes(&mut own);
                    match secure::respond(&mut radio, &secret, &own, gone.wait()).await {
                        Ok(Some(distance)) => defmt::info!("{} m", distance),
                        Ok(None) => break,
                        Err(problem) => defmt::warn!("{}", problem),
                    }
                }
            };
            join(events, ranging).await;
        }
    };
    join(async { runner.run().await.unwrap() }, lock).await;
}

async fn advertise<'v, 's, C: Controller>(
    peripheral: &mut Peripheral<'v, C, DefaultPacketPool>,
    server: &'s Server<'v>,
) -> Option<GattConnection<'v, 's, DefaultPacketPool>> {
    let mut data = [0; 31];
    let len = AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::CompleteLocalName(b"Secure lock"),
        ],
        &mut data,
    )
    .unwrap();
    let advertisement = Advertisement::ConnectableScannableUndirected {
        adv_data: &data[..len],
        scan_data: &[],
    };
    let advertiser = peripheral
        .advertise(&Default::default(), advertisement)
        .await
        .unwrap();
    defmt::info!("advertising");
    let connection = advertiser.accept().await.ok()?;
    connection.with_attribute_server(server).ok()
}

/// Handles the connection until it ends.
async fn serve(connection: &GattConnection<'_, '_, DefaultPacketPool>) {
    loop {
        match connection.next().await {
            GattConnectionEvent::Disconnected { reason } => {
                defmt::info!("disconnected: {}", reason);
                return;
            }
            GattConnectionEvent::PairingComplete { security_level, .. } => {
                defmt::info!("paired: {}", security_level);
            }
            GattConnectionEvent::PairingFailed(error) => {
                defmt::warn!("pairing failed: {}", error);
            }
            // The server answers reads by itself, and refuses the secret to a
            // connection without encryption.
            GattConnectionEvent::Gatt { event } => match event.accept() {
                Ok(reply) => reply.send().await,
                Err(error) => defmt::warn!("no reply: {}", error),
            },
            _ => {}
        }
    }
}
