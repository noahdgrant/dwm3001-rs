//! Reads the DW3110's device ID with blocking SPI, without an async executor.
//!
//! This is the quickest check that the board and the radio's wiring work.
#![no_std]
#![no_main]

use cortex_m_rt::entry;
use defmt_rtt as _;
use dwm3001cdk::dwm3001c::uwb::Frequency;
use dwm3001cdk::embassy_nrf::{bind_interrupts, peripherals, spim};
use dwm3001cdk::{Dwm3001cdk, config};
use embedded_hal::spi::{Operation, SpiDevice};
use panic_probe as _;

bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

#[entry]
fn main() -> ! {
    let mut board = Dwm3001cdk::new(config());
    let mut uwb = board.uwb.into_uwb(Irqs, Frequency::M4);
    uwb.reset.reset_blocking();

    // A read of register file 0x00 at offset 0x00, DEV_ID.
    let mut id = [0; 4];
    uwb.spi
        .transaction(&mut [Operation::Write(&[0x00]), Operation::Read(&mut id)])
        .unwrap();
    let id = u32::from_le_bytes(id);

    // The low byte is the version and revision.
    if id >> 8 == 0x00de_ca03 {
        defmt::info!("DW3110 found, device ID {=u32:#010x}", id);
        board.leds.d9.on();
    } else {
        defmt::error!("unexpected device ID {=u32:#010x}", id);
        board.leds.d12.on();
    }

    loop {
        cortex_m::asm::wfi();
    }
}
