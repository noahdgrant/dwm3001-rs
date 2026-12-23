//! Measures the distance to a board that runs `secure_ranging_initiator`. See that
//! example for how it works.
//!
//! This board does not use the clock offset, because the STS does not protect it.
//! That is why it needs the report, and why the initiator does not work out a
//! distance of its own.
//!
//! Before you open a door because of a distance, ask for a few measurements in a
//! row that agree. An attacker who sends noise can still get lucky now and then.
//!
//! It uses only the module, so it runs on any board that has one.
#![no_std]
#![no_main]

#[path = "common/secure.rs"]
mod secure;

use defmt_rtt as _;
use dw3110::{Dw3110, Error, Start, Ticks, ranging};
use dwm3001c::embassy_nrf::rng::{self, Rng};
use dwm3001c::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001c::uwb::Frequency;
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::Delay;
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
        // Agree on keys. Anyone can send a hello, but only a board that knows the
        // secret can go on from there.
        let mut own = [0; 16];
        rng.fill_bytes(&mut own).await;
        radio.set_sts(&SETUP_KEY, 0).await.expect("no STS");
        let hello = match radio.receive(&mut buffer, Start::Now, None).await {
            Ok(frame) => frame.payload,
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad hello: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("receive failed: {}", error),
        };
        let Some((&HELLO, their)) = hello.split_first() else {
            continue;
        };
        let Ok(their) = their.try_into() else {
            continue;
        };
        let keys = Keys::new(their, &own);
        let welcome = keys.sign(WELCOME, &own, &mut out);
        if let Err(error) = radio.transmit(welcome, Start::Now).await {
            defmt::panic!("welcome failed: {}", error);
        }

        // Measure. The nonce can start at zero because the key is new.
        radio.set_sts(&keys.sts, 0).await.expect("no STS");
        let poll = match radio.receive(&mut buffer, Start::Now, Some(TIMEOUT)).await {
            Ok(frame) => frame,
            Err(Error::Timeout) => {
                defmt::warn!("no poll");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad poll: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("receive failed: {}", error),
        };
        if keys.verify(POLL, poll.payload).is_none() {
            defmt::warn!("the poll is not from the initiator");
            continue;
        }

        let wanted = poll.received_at + REPLY_TIME;
        let reply = radio.send_time(wanted).since(poll.received_at);
        let answer = keys.sign(ANSWER, &[], &mut out);
        let (answer_sent, report) = match radio
            .transmit_then_receive(answer, Start::At(wanted), &mut buffer, Some(TIMEOUT))
            .await
        {
            Ok(result) => result,
            Err(Error::StartPassed) => {
                defmt::warn!("answer was too late");
                continue;
            }
            Err(Error::Timeout) => {
                defmt::warn!("no report");
                continue;
            }
            Err(Error::BadFrame(kind)) => {
                defmt::warn!("bad report: {}", kind);
                continue;
            }
            Err(error) => defmt::panic!("answer failed: {}", error),
        };
        let times = keys.verify(REPORT, report.payload);
        let Some(times) = times.and_then(|t| <[u8; 16]>::try_from(t).ok()) else {
            defmt::warn!("the report is not from the initiator");
            continue;
        };

        let times = u128::from_le_bytes(times);
        let their_round = Ticks::new(times as u64);
        let their_reply = Ticks::new((times >> 64) as u64);
        let round = report.received_at.since(answer_sent);
        let distance = ranging::double_sided(their_round, reply, round, their_reply);
        defmt::info!("{} m", distance);
    }
}
