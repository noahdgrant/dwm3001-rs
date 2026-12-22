#![no_std]
#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

pub mod accel;
mod module;
pub mod uwb;

pub use embassy_nrf;
pub use module::{BleResources, Config, Dwm3001c, Pads, Peripherals, config};
