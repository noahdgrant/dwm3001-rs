//! Lets another board measure its distance to this one, in a way that an attacker
//! cannot shorten. Run `secure_ranging_responder` on the other board, which is the
//! one that works out the distance: think of this board as the key, and the other
//! as the lock.
//!
//! Each measurement takes five frames:
//!
//! 1. This board sends a hello with random bytes.
//! 2. The responder sends a welcome with its own random bytes. Together with a
//!    secret that both boards know, they give new keys for this measurement.
//! 3. This board sends a poll.
//! 4. The responder sends an answer.
//! 5. This board sends a report with its own times.
//!
//! Two things protect the last three frames. The scrambled timestamp sequence
//! (STS) protects *when* a frame arrives. The tag at the end of each frame
//! protects *what it says*: without that, an attacker could change the times in
//! the report.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "common/secure.rs"]
mod secure;

use defmt_rtt as _;
use dw3110::{Dw3110, Error, Start};
use dwm3001c::embassy_nrf::rng::{self, Rng};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use panic_probe as _;
use secure::{ANSWER, HELLO, Keys, POLL, REPLY_TIME, REPORT, SETUP_KEY, TIMEOUT, WELCOME};

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
    RNG => rng::InterruptHandler<peripherals::RNG>;
});

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut rng = Rng::new(module.ble.rng, Irqs);
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    uwb.reset.reset().await;
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
    radio
        .init(secure::radio_config())
        .await
        .expect("init failed");
    defmt::info!("DW3110 ready");

    let mut buffer = [0; 125];
    let mut out = [0; 125];
    loop {
        Timer::after_millis(100).await;

        // Agree on keys.
        let mut own = [0; 16];
        rng.fill_bytes(&mut own).await;
        out[0] = HELLO;
        out[1..17].copy_from_slice(&own);
        radio.set_sts(&SETUP_KEY, 0).await.expect("no STS");
        let result = radio
            .transmit_then_receive(&out[..17], Start::Now, &mut buffer, Some(TIMEOUT))
            .await;
        let welcome = match result {
            Ok((_, frame)) => frame.payload,
            Err(Error::Timeout) => {
                defmt::warn!("no welcome");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad welcome: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("hello failed: {}", error),
        };
        let Some(their) = welcome.get(1..17).and_then(|b| b.try_into().ok()) else {
            continue;
        };
        let keys = Keys::new(&own, their);
        if keys.verify(WELCOME, welcome).is_none() {
            defmt::warn!("the welcome is not from the responder");
            continue;
        }

        // Give the responder time to work out the keys as well.
        Timer::after_millis(5).await;

        // Measure. The nonce can start at zero because the key is new.
        radio.set_sts(&keys.sts, 0).await.expect("no STS");
        let poll = keys.sign(POLL, &[], &mut out);
        let (poll_sent, answer) = match radio
            .transmit_then_receive(poll, Start::Now, &mut buffer, Some(TIMEOUT))
            .await
        {
            Ok(result) => result,
            Err(Error::Timeout) => {
                defmt::warn!("no answer");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad answer: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("poll failed: {}", error),
        };
        if keys.verify(ANSWER, answer.payload).is_none() {
            defmt::warn!("the answer is not from the responder");
            continue;
        }

        let round = answer.received_at.since(poll_sent);
        let wanted = answer.received_at + REPLY_TIME;
        let reply = radio.send_time(wanted).since(answer.received_at);
        let mut times = [0; 16];
        times[..8].copy_from_slice(&round.get().to_le_bytes());
        times[8..].copy_from_slice(&reply.get().to_le_bytes());
        let report = keys.sign(REPORT, &times, &mut out);
        match radio.transmit(report, Start::At(wanted)).await {
            Ok(_) => defmt::info!("measured"),
            Err(Error::StartPassed) => defmt::warn!("report was too late"),
            Err(error) => defmt::panic!("report failed: {}", error),
        }
    }
}
