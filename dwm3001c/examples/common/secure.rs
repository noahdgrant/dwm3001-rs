//! What `secure_ranging_initiator` and `secure_ranging_responder` share: the
//! radio settings, the keys, and the frames.

use core::time::Duration;

use aes::Aes128;
use cmac::{Cmac, KeyInit, Mac};
use dw3110::{Config, PreambleLength, StsLength, Ticks};

/// The secret that both boards know. Everything else is safe to overhear.
///
/// This one is public, so **use your own**, and a different one for every pair of
/// boards. You could share it over an encrypted Bluetooth LE connection.
const SECRET: [u8; 16] = *b"not a secret key";

/// The STS key for the first two frames. It can be public, because nothing uses
/// their receive times.
pub const SETUP_KEY: [u8; 16] = [0; 16];

/// From receiving a frame to sending the answer. This has to cover checking one
/// frame and signing the next.
pub const REPLY_TIME: Ticks = Ticks::from_micros(3000);
/// How long to wait for an answer.
pub const TIMEOUT: Duration = Duration::from_millis(20);

pub const HELLO: u8 = 1;
pub const WELCOME: u8 = 2;
pub const POLL: u8 = 3;
pub const ANSWER: u8 = 4;
pub const REPORT: u8 = 5;

const TAG: usize = 8;

/// Random bytes that make every measurement different.
pub type Random = [u8; 16];

pub fn radio_config() -> Config {
    Config {
        // With a shorter preamble, the chip rejects more good frames.
        preamble_length: PreambleLength::Symbols512,
        sts: Some(StsLength::Units64),
        ..Config::default()
    }
}

/// Keys for a single measurement.
pub struct Keys {
    pub sts: [u8; 16],
    mac: [u8; 16],
}

impl Keys {
    /// Both boards add random bytes, so neither can be tricked into using old
    /// keys again.
    pub fn new(initiator: &Random, responder: &Random) -> Self {
        let derive = |label: u8| {
            let mut mac = cmac(&SECRET);
            mac.update(&[label]);
            mac.update(initiator);
            mac.update(responder);
            mac.finalize().into_bytes().into()
        };
        Self {
            sts: derive(1),
            mac: derive(2),
        }
    }

    /// Makes a frame of a kind, a message and a tag that proves where the frame
    /// comes from.
    pub fn sign<'a>(&self, kind: u8, message: &[u8], buffer: &'a mut [u8]) -> &'a [u8] {
        let signed = 1 + message.len();
        buffer[0] = kind;
        buffer[1..signed].copy_from_slice(message);
        let mut mac = cmac(&self.mac);
        mac.update(&buffer[..signed]);
        buffer[signed..][..TAG].copy_from_slice(&mac.finalize().into_bytes()[..TAG]);
        &buffer[..signed + TAG]
    }

    /// The message in a frame, if the frame is of this kind and its tag is right.
    pub fn verify<'a>(&self, kind: u8, frame: &'a [u8]) -> Option<&'a [u8]> {
        let (signed, tag) = frame.split_last_chunk::<TAG>()?;
        let mut mac = cmac(&self.mac);
        mac.update(signed);
        mac.verify_truncated_left(tag).ok()?;
        let (&k, message) = signed.split_first()?;
        (k == kind).then_some(message)
    }
}

fn cmac(key: &[u8; 16]) -> Cmac<Aes128> {
    Cmac::new(key.into())
}
