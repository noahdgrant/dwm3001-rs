//! Lets a board that runs `secure_lock` measure its distance to this one. See that
//! example for how it works, and for what it does not protect against.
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
use embassy_futures::select::{Either, select};
use embassy_nrf::{bind_interrupts, peripherals, spim};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Delay, Duration, Timer, with_timeout};
use panic_probe as _;
use rand_chacha::rand_core::RngCore;
use static_cell::StaticCell;
use trouble_host::prelude::*;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

const SERVICE: Uuid = uuid(0x01);
const SECRET: Uuid = uuid(0x02);

/// The UUIDs in `secure_lock`.
const fn uuid(last: u8) -> Uuid {
    Uuid::new_long([
        last, 0x30, 0x6d, 0x0c, 0x1f, 0x2f, 0x56, 0x9a, 0x0e, 0x4b, 0x1b, 0x3c, 0x1e, 0x7f, 0x1a,
        0x5d,
    ])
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

    let features =
        |builder: nrf_sdc::Builder| builder.support_scan().support_central().central_count(1);
    static MEMORY: StaticCell<nrf_sdc::Mem<2136>> = StaticCell::new();
    let memory = MEMORY.init(nrf_sdc::Mem::new());
    let (controller, mut rng) = bluetooth::controller(spawner, module.ble, features, memory);

    static RESOURCES: StaticCell<HostResources<DefaultPacketPool, 1, 3>> = StaticCell::new();
    let stack = trouble_host::new(controller, RESOURCES.init(HostResources::new()))
        .set_random_address(bluetooth::address())
        .build();
    let mut central = stack.central();
    let mut runner = stack.runner();

    let key = async {
        loop {
            defmt::info!("looking for the lock");
            let config = ConnectConfig {
                connect_params: Default::default(),
                scan_config: ScanConfig {
                    filter_accept_list: &[bluetooth::lock_address()],
                    ..Default::default()
                },
            };
            let connection = match central.connect(&config).await {
                Ok(connection) => connection,
                Err(error) => {
                    defmt::warn!("no connection: {}", error);
                    continue;
                }
            };
            defmt::info!("connected");

            let secret = async {
                pair(&connection).await?;
                read_secret(&stack, &connection).await
            };
            let secret = with_timeout(Duration::from_secs(10), secret).await;
            let Ok(Some(secret)) = secret else {
                defmt::warn!("no secret");
                connection.disconnect();
                wait_for_end(&connection).await;
                continue;
            };
            defmt::info!("got the secret");

            // Do not drop the ranging when the connection ends: that could cut off
            // an SPI transfer. Tell it to stop instead.
            let gone = Signal::<NoopRawMutex, ()>::new();
            let events = async {
                wait_for_end(&connection).await;
                gone.signal(());
            };
            let ranging = async {
                while !gone.signaled() {
                    let mut own = [0; 16];
                    rng.fill_bytes(&mut own);
                    match secure::initiate(&mut radio, &secret, &own).await {
                        Ok(()) => defmt::info!("measured"),
                        Err(problem) => defmt::warn!("{}", problem),
                    }
                    Timer::after_millis(200).await;
                }
            };
            join(events, ranging).await;
        }
    };
    join(async { runner.run().await.unwrap() }, key).await;
}

/// Encrypts the connection. `None` means that it did not work.
async fn pair(connection: &Connection<'_, DefaultPacketPool>) -> Option<()> {
    connection.request_security().ok()?;
    loop {
        match connection.next().await {
            ConnectionEvent::PairingComplete { security_level, .. } => {
                defmt::info!("paired: {}", security_level);
                return security_level.encrypted().then_some(());
            }
            ConnectionEvent::PairingFailed(error) => {
                defmt::warn!("pairing failed: {}", error);
                return None;
            }
            ConnectionEvent::Disconnected { .. } => return None,
            _ => {}
        }
    }
}

async fn read_secret<C: Controller>(
    stack: &Stack<'_, C, DefaultPacketPool>,
    connection: &Connection<'_, DefaultPacketPool>,
) -> Option<[u8; 16]> {
    let client = GattClient::<C, DefaultPacketPool, 4>::new(stack, connection)
        .await
        .ok()?;
    let read = async {
        let services = client.services_by_uuid(&SERVICE).await.ok()?;
        let characteristic: Characteristic<[u8; 16]> = client
            .characteristic_by_uuid(services.first()?, &SECRET)
            .await
            .ok()?;
        let mut secret = [0; 16];
        let length = client
            .read_characteristic(&characteristic, &mut secret)
            .await
            .ok()?;
        (length == secret.len()).then_some(secret)
    };
    match select(client.task(), read).await {
        Either::First(_) => None,
        Either::Second(secret) => secret,
    }
}

async fn wait_for_end(connection: &Connection<'_, DefaultPacketPool>) {
    loop {
        if let ConnectionEvent::Disconnected { reason } = connection.next().await {
            defmt::info!("disconnected: {}", reason);
            return;
        }
    }
}
