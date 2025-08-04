use embassy_nrf::Peri;
pub use embassy_nrf::config::Config;
use embassy_nrf::gpio::{Input, Level, Output, OutputDrive, Pin, Pull};
pub use embassy_nrf::interrupt::Priority;
use embassy_nrf::peripherals::{
    P0_00, P0_01, P0_02, P0_03, P0_04, P0_05, P0_06, P0_08, P0_09, P0_10, P0_12, P0_13, P0_16,
    P0_17, P0_20, P0_26, P1_00, P1_02, P1_08, PPI_CH0, PPI_CH1, PWM0, PWM1, PWM2, PWM3, RNG, SAADC,
    TIMER0, TWISPI0, TWISPI1, UARTE0, UARTE1,
};
pub use embassy_nrf::wdt;

/// Represents all the peripherals and pins available for the DWM3001 module.
pub struct DWM3001 {
    /// UART0 peripheral
    pub uarte0: Peri<'static, UARTE0>,
    /// UART1 peripheral
    pub uarte1: Peri<'static, UARTE1>,
    /// TIMER0 peripheral
    pub timer0: Peri<'static, TIMER0>,

    /// P0 connector pin
    pub p0: Peri<'static, P0_02>,
    /// P1 connector pin
    pub p1: Peri<'static, P0_03>,
    /// P2 connector pin
    pub p2: Peri<'static, P0_04>,
    /// P8 connector pin
    pub p8: Peri<'static, P0_10>,
    /// P9 connector pin
    pub p9: Peri<'static, P0_09>,
    /// P12 connector pin
    pub p12: Peri<'static, P0_12>,
    /// P13 connector pin
    pub p13: Peri<'static, P0_17>,
    /// P14 connector pin
    pub p14: Peri<'static, P0_01>,
    /// P15 connector pin
    pub p15: Peri<'static, P0_13>,
    /// P16 connector pin
    pub p16: Peri<'static, P1_02>,
    /// P19 connector pin
    pub p19: Peri<'static, P0_26>,
    /// P20 connector pin
    pub p20: Peri<'static, P1_00>,

    /// Internal I2C/TWI SCL to accelerometer & debug MCU
    pub i2c_int_scl: Peri<'static, P0_08>,
    /// Internal I2C/TWI SDA to accelerometer & debug MCU
    pub i2c_int_sda: Peri<'static, P0_16>,

    /// UART TX to debug MCU
    pub uart_int_tx: Peri<'static, P1_08>,
    /// UART RX to debug MCU
    pub uart_int_rx: Peri<'static, P0_06>,

    /// SPI0/I2C0 peripheral
    pub twispi0: Peri<'static, TWISPI0>,
    /// SPI1/I2C1 peripheral
    pub twispi1: Peri<'static, TWISPI1>,
    /// PWM0 peripheral
    pub pwm0: Peri<'static, PWM0>,
    /// PWM1 peripheral
    pub pwm1: Peri<'static, PWM1>,
    /// PWM2 peripheral
    pub pwm2: Peri<'static, PWM2>,
    /// PWM3 peripheral
    pub pwm3: Peri<'static, PWM3>,
    /// PPI channel 0
    pub ppi_ch0: Peri<'static, PPI_CH0>,
    /// PPI channel 1
    pub ppi_ch1: Peri<'static, PPI_CH1>,
    /// Random number generator
    pub rng: Peri<'static, RNG>,
    /// Analog digital converter
    pub saadc: Peri<'static, SAADC>,
}

impl DWM3001 {
    fn take() -> Option<Self> {
        todo!()
    }
    fn new(config: embassy_nrf::config::Config) -> Self {
        let p = embassy_nrf::init(config);

        Self {
            uarte0: p.UARTE0,
            uarte1: p.UARTE1,
            timer0: p.TIMER0,
            p0: p.P0_02,
            p1: p.P0_03,
            p2: p.P0_04,
            p8: p.P0_10,
            p9: p.P0_09,
            p12: p.P0_12,
            p13: p.P0_17,
            p14: p.P0_01,
            p15: p.P0_13,
            p16: p.P1_02,
            p19: p.P0_26,
            p20: p.P1_00,
            i2c_int_scl: p.P0_08,
            i2c_int_sda: p.P0_16,
            uart_int_tx: p.P1_08,
            uart_int_rx: p.P0_06,
            ppi_ch0: p.PPI_CH0,
            ppi_ch1: p.PPI_CH1,
            twispi0: p.TWISPI0,
            twi,
        }
    }
}
