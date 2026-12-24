//! Checks everything about the UWB radio that one board can check on its own.
//!
//! It cannot check that frames arrive. Use `uwb_tx` and `uwb_rx` on two boards for
//! that.
#![no_std]
#![no_main]

use core::time::Duration;

use defmt::{assert, assert_eq, info, unwrap};
use defmt_rtt as _;
use dw3110::{Channel, Config, DataRate, Dw3110, Error, PreambleLength, Start, Ticks};
use dwm3001c::embassy_nrf::{bind_interrupts, gpio::Input, peripherals, spim};
use dwm3001c::uwb::{Frequency, UwbReset, UwbSpi};
use dwm3001c::{Dwm3001c, config};
use embassy_executor::Spawner;
use embassy_time::{Delay, Instant, Timer};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

type Radio = Dw3110<UwbSpi, Input<'static>, Delay>;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let module = Dwm3001c::new(config());
    let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
    let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);

    let default = Config::default();
    let channel_5 = Config {
        channel: Channel::Ch5,
        ..default
    };
    let long_range = Config {
        data_rate: DataRate::Kbps850,
        preamble_length: PreambleLength::Symbols4096,
        extended_frames: true,
        ..default
    };
    for config in [default, channel_5, long_range] {
        info!("{}", config);
        check(&mut radio, &mut uwb.reset, config).await;
    }

    // Without a reset in between, the chip is not ready to be set up again.
    let result = radio.init(default).await;
    assert_eq!(result, Err(Error::NotReady));

    info!("all checks passed");
}

async fn check(radio: &mut Radio, reset: &mut UwbReset, config: Config) {
    reset.reset().await;
    let begin = Instant::now();
    unwrap!(radio.init(config).await);
    info!("  init: {} us", begin.elapsed().as_micros());

    check_registers(radio).await;
    check_clock(radio).await;
    check_transmit(radio, &config).await;
    check_receive(radio).await;

    unwrap!(radio.sleep().await);
    Timer::after_millis(10).await;
    let result = radio.transmit(&[], Start::Now).await;
    assert_eq!(result, Err(Error::NotRunning));
    let begin = Instant::now();
    unwrap!(radio.wake().await);
    info!("  wake: {} us", begin.elapsed().as_micros());

    check_clock(radio).await;
    check_transmit(radio, &config).await;
    check_receive(radio).await;
}

/// What goes into the chip's scratch memory must come out again.
async fn check_registers(radio: &mut Radio) {
    const SCRATCH_RAM: u8 = 0x16;
    let written: [u8; 127] = core::array::from_fn(|i| i as u8 ^ 0xa5);
    unwrap!(radio.write_register(SCRATCH_RAM, 0, &written).await);
    let mut read = [0; 127];
    unwrap!(radio.read_register(SCRATCH_RAM, 0, &mut read).await);
    assert_eq!(read, written);
    unwrap!(radio.read_register(SCRATCH_RAM, 100, &mut read[..2]).await);
    assert_eq!(read[..2], written[100..102]);
}

/// The chip's clock must agree with the MCU's.
async fn check_clock(radio: &mut Radio) {
    let begin = unwrap!(radio.now().await);
    Timer::after_millis(100).await;
    let elapsed = unwrap!(radio.now().await).since(begin);
    info!("  100 ms on the chip's clock: {}", elapsed);
    assert!(elapsed > Ticks::from_micros(99_900) && elapsed < Ticks::from_micros(100_500));
}

async fn check_transmit(radio: &mut Radio, config: &Config) {
    let payload = [0x5a; 1021];
    let payload = &payload[..config.max_payload()];
    for length in [0, 1, payload.len()] {
        let begin = Instant::now();
        let before = unwrap!(radio.now().await);
        let sent_at = unwrap!(radio.transmit(&payload[..length], Start::Now).await);
        let after = unwrap!(radio.now().await);
        assert!(sent_at.since(before) < after.since(before));
        info!(
            "  sent {} bytes: {} us",
            length,
            begin.elapsed().as_micros()
        );
    }

    // At a set time, to the tick.
    for micros in [6_000, 6_001, 50_000] {
        let wanted = unwrap!(radio.now().await) + Ticks::from_micros(micros);
        let sent_at = unwrap!(radio.transmit(b"on time", Start::At(wanted)).await);
        assert_eq!(sent_at, radio.send_time(wanted));
    }

    // Too late, by anything from a second to just under the preamble's length.
    for micros in [1_000_000, 1_000, 100, 10, 1] {
        let wanted = unwrap!(radio.now().await) - Ticks::from_micros(micros);
        let result = radio.transmit(b"late", Start::At(wanted)).await;
        assert_eq!(result, Err(Error::StartPassed));
    }
    let mut late = 0;
    for micros in 0..500 {
        let wanted = unwrap!(radio.now().await) + Ticks::from_micros(micros);
        match radio.transmit(b"late?", Start::At(wanted)).await {
            Ok(sent_at) => assert_eq!(sent_at, radio.send_time(wanted)),
            Err(Error::StartPassed) => late += 1,
            Err(error) => defmt::panic!("{} us ahead: {}", micros, error),
        }
    }
    info!("  {} of 500 close start times were too late", late);
}

async fn check_receive(radio: &mut Radio) {
    let mut buffer = [0; 1021];
    let timeout = Some(Duration::from_millis(50));

    let begin = Instant::now();
    quiet(radio.receive(&mut buffer, Start::Now, timeout).await.err());
    info!("  50 ms timeout: {} us", begin.elapsed().as_micros());

    let start = unwrap!(radio.now().await) + Ticks::from_micros(20_000);
    let begin = Instant::now();
    quiet(
        radio
            .receive(&mut buffer, Start::At(start), timeout)
            .await
            .err(),
    );
    info!("  the same 20 ms later: {} us", begin.elapsed().as_micros());

    let start = unwrap!(radio.now().await) - Ticks::from_micros(1_000);
    let result = radio.receive(&mut buffer, Start::At(start), None).await;
    assert_eq!(result, Err(Error::StartPassed));

    let stop = Timer::after_millis(20);
    match radio.receive_until(&mut buffer, Start::Now, stop).await {
        Ok(None) => info!("  stopped receiving"),
        Ok(Some(frame)) => info!("  heard {}", frame),
        Err(error) => quiet(Some(error)),
    }

    let start = unwrap!(radio.now().await) + Ticks::from_micros(6_000);
    quiet(
        radio
            .transmit_then_receive(b"anyone?", Start::At(start), &mut buffer, timeout)
            .await
            .err(),
    );
}

/// Nobody is sending, so receiving must end in a timeout. Noise, or another UWB
/// device, can also cause a bad frame or even a good one.
fn quiet<S: defmt::Format, I: defmt::Format>(error: Option<Error<S, I>>) {
    match error {
        Some(Error::Timeout) => {}
        None => info!("  heard a frame"),
        Some(Error::BadFrame(kind)) => info!("  heard a bad frame: {}", kind),
        Some(error) => defmt::panic!("receive failed: {}", error),
    }
}
