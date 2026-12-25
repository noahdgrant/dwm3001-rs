//! What the Bluetooth examples share: the controller, and the settings that it needs.
//!
//! The cargo features choose the controller: `softdevice-controller` for Nordic's,
//! which is the default, or `nimble` for the one from Apache NimBLE. The functions
//! `peripheral` and `central` start it.
// Each example uses only a part of this.
#![allow(dead_code, unused_imports)]

use embassy_nrf::config::{Config, HfclkSource};
use embassy_nrf::interrupt::{self, InterruptExt, Priority};
use embassy_nrf::pac;
use trouble_host::prelude::*;

#[cfg(all(feature = "nimble", feature = "softdevice-controller"))]
compile_error!(
    "Choose one Bluetooth controller: `nimble` needs `--no-default-features`, which turns off \
     `softdevice-controller`."
);
#[cfg(not(any(feature = "nimble", feature = "softdevice-controller")))]
compile_error!(
    "Choose a Bluetooth controller with the feature `softdevice-controller` or `nimble`."
);

#[cfg(all(feature = "nimble", not(feature = "softdevice-controller")))]
mod nimble;
#[cfg(feature = "softdevice-controller")]
mod softdevice;

#[cfg(all(feature = "nimble", not(feature = "softdevice-controller")))]
pub use nimble::{central, peripheral};
#[cfg(feature = "softdevice-controller")]
pub use softdevice::{central, peripheral};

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
