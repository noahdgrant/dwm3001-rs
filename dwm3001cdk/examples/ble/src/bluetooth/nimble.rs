//! The controller from Apache NimBLE, which is open source. Experimental.
//!
//! NimBLE also uses PPI channels 4 to 7 and the ECB, CCM and AAR peripherals, which
//! are not in [`BleResources`]. Do not use them for anything else.

use apache_nimble::controller::{NimbleController, NimbleControllerTask};
use dwm3001cdk::BleResources;
use embassy_executor::Spawner;
use embassy_nrf::rng::Rng;
use rand_chacha::ChaCha12Rng;
use rand_chacha::rand_core::SeedableRng;

type BleController = NimbleController;

/// Starts the controller for an example that advertises and accepts one connection.
///
/// The controller keeps the hardware random number generator, so this also returns
/// another generator that starts from it.
pub fn peripheral(spawner: Spawner, ble: BleResources) -> (BleController, ChaCha12Rng) {
    controller(spawner, ble)
}

/// Like [`peripheral`], for an example that makes one connection itself.
pub fn central(spawner: Spawner, ble: BleResources) -> (BleController, ChaCha12Rng) {
    controller(spawner, ble)
}

#[embassy_executor::task]
async fn nimble_task(task: NimbleControllerTask) -> ! {
    task.run().await
}

/// NimBLE is built with support for both roles.
fn controller(spawner: Spawner, ble: BleResources) -> (BleController, ChaCha12Rng) {
    let mut seed = [0; 32];
    // Dropping this frees the generator for NimBLE.
    Rng::new_blocking(ble.rng).blocking_fill_bytes(&mut seed);

    apache_nimble::initialize_nimble();
    let controller = NimbleController::new();
    spawner.spawn(nimble_task(controller.create_task()).unwrap());
    (controller, ChaCha12Rng::from_seed(seed))
}
