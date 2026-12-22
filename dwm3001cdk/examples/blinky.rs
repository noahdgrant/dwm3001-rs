//! Blinks D9, and lights D10 while SW2 is pressed.
#![no_std]
#![no_main]

use defmt_rtt as _;
use dwm3001cdk::{Dwm3001cdk, config};
use embassy_executor::Spawner;
use embassy_time::{Duration, Ticker};
use panic_probe as _;

#[embassy_executor::task]
async fn blink(mut led: dwm3001cdk::Led) {
    let mut ticker = Ticker::every(Duration::from_millis(500));
    loop {
        led.toggle();
        ticker.next().await;
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let board = Dwm3001cdk::new(config());
    let mut leds = board.leds;
    let mut button = board.sw2;

    spawner.spawn(blink(leds.d9).unwrap());

    loop {
        button.wait_for_press().await;
        leds.d10.on();
        defmt::info!("pressed");
        button.wait_for_release().await;
        leds.d10.off();
    }
}
