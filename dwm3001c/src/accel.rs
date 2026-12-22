//! The LIS2DH12 accelerometer, on I2C.
//!
//! The bus also leaves the module on pads 14 (SDA) and 15 (SCL), so it can be
//! shared with devices outside the module.

use embassy_nrf::Peri;
use embassy_nrf::gpio::{Input, Pull};
use embassy_nrf::interrupt::typelevel::{Binding, TWISPI0 as TWISPI0_IRQ};
use embassy_nrf::peripherals::{P0_16, P0_24, P1_04, TWISPI0};
use embassy_nrf::twim::{self, Twim};

/// The accelerometer's 7-bit I2C address.
pub const ADDRESS: u8 = 0x19;

/// The nRF52833 resources wired to the LIS2DH12.
pub struct AccelResources {
    /// I2C peripheral.
    pub twi: Peri<'static, TWISPI0>,
    /// SDA, also on pad 14
    pub sda: Peri<'static, P0_24>,
    /// SCL, also on pad 15
    pub scl: Peri<'static, P1_04>,
    /// INT1
    pub int1: Peri<'static, P0_16>,
}

impl AccelResources {
    /// Sets up the bus at 400 kHz, with the nRF52833's pull-ups, and the interrupt
    /// line.
    ///
    /// `tx_buffer` holds data that is written from flash, which the I2C
    /// peripheral's DMA cannot read. It has to fit the longest such write.
    pub fn into_accel(
        self,
        irqs: impl Binding<TWISPI0_IRQ, twim::InterruptHandler<TWISPI0>> + 'static,
        tx_buffer: &'static mut [u8],
    ) -> Accel {
        let mut config = twim::Config::default();
        config.frequency = twim::Frequency::K400;
        config.sda_pullup = true;
        config.scl_pullup = true;

        Accel {
            i2c: Twim::new(self.twi, irqs, self.sda, self.scl, config, tx_buffer),
            int1: Input::new(self.int1, Pull::None),
        }
    }
}

/// The LIS2DH12, ready to hand to a driver.
pub struct Accel {
    /// The I2C bus. The accelerometer is at [`ADDRESS`].
    pub i2c: Twim<'static>,
    /// The INT1 line, active high unless the accelerometer is told otherwise.
    pub int1: Input<'static>,
}
