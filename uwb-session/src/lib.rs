#![doc = include_str!("../README.md")]
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cipher;
mod controlee;
mod controller;
mod error;
mod frame;
mod keys;
mod message;
mod params;
mod ranging;
mod session;
#[cfg(test)]
mod simulator;
mod step;
#[cfg(test)]
mod tests;
mod time;

pub use cipher::{Aes128, SoftwareAes};
pub use controlee::Controlee;
pub use controller::Controller;
pub use error::{ParamsError, ReadError};
pub use frame::Frame;
pub use keys::Sts;
pub use message::{Angle, RangingResult};
pub use params::{Addresses, Channel, Params, PreambleCode, RadioSettings, Sfd, VUpper};
pub use ranging::TimeOfFlight;
pub use session::Session;
pub use step::{Cause, End, Failure, Limits, Message, Outcome, RoundReport, Step};
pub use time::{FrameStart, Instant, Rmarker, Window};
