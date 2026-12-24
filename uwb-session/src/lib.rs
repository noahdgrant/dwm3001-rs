#![doc = include_str!("../README.md")]
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod error;
mod frame;
mod keys;
mod message;
mod params;
mod ranging;
mod session;
#[cfg(test)]
mod tests;

pub use error::{ParamsError, ReadError};
pub use frame::Frame;
pub use keys::Sts;
pub use message::{Action, Angle, Control, RangingResult, Report, Round, Schedule};
pub use params::{Addresses, Channel, Params, PreambleCode, RadioSettings, Sfd, VUpper};
pub use ranging::{Intervals, TimeOfFlight, time_of_flight};
pub use session::Session;
