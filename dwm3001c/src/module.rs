use embassy_nrf::config::{HfclkSource, LfclkSource};
use embassy_nrf::{Peri, peripherals};

pub use embassy_nrf::config::Config;

use crate::accel::AccelResources;
use crate::uwb::UwbResources;

/// The nRF52833 configuration that matches the module.
///
/// It runs both clocks from the module's crystals and turns on the DC/DC converter,
/// whose inductors the module has. The rest is Embassy's default.
pub fn config() -> Config {
    let mut config = Config::default();
    config.hfclk_source = HfclkSource::ExternalXtal;
    config.lfclk_source = LfclkSource::ExternalXtal;
    config.dcdc.reg1 = true;
    config
}

/// The peripherals and pins of the DWM3001C module.
pub struct Dwm3001c {
    /// The DW3110 UWB transceiver
    pub uwb: UwbResources,
    /// The LIS2DH12 accelerometer
    pub accel: AccelResources,
    /// The peripherals that Nordic's Bluetooth controller uses
    pub ble: BleResources,
    /// The pins on the module's pads
    pub pads: Pads,
    /// The peripherals that nothing in the module needs
    pub peripherals: Peripherals,
}

/// The nRF52833 pins on the module's pads, named after their port.
///
/// Three pins are missing on purpose: P0.00 and P0.01 have the 32.768 kHz crystal, and
/// P0.18 is the reset pad. The I2C bus on pads 14 and 15 is in [`AccelResources`].
pub struct Pads {
    /// P0.10 / NFC2, pad 4
    #[cfg(feature = "nfc-pins-as-gpio")]
    pub p0_10: Peri<'static, peripherals::P0_10>,
    /// P0.09 / NFC1, pad 5
    #[cfg(feature = "nfc-pins-as-gpio")]
    pub p0_09: Peri<'static, peripherals::P0_09>,
    /// NFC tag, on pads 4 and 5
    #[cfg(not(feature = "nfc-pins-as-gpio"))]
    pub nfct: Peri<'static, peripherals::NFCT>,
    /// P0.17, pad 6
    pub p0_17: Peri<'static, peripherals::P0_17>,
    /// P0.14, pad 7
    pub p0_14: Peri<'static, peripherals::P0_14>,
    /// P0.22, pad 8
    pub p0_22: Peri<'static, peripherals::P0_22>,
    /// P0.05 / AIN3, pad 9
    pub p0_05: Peri<'static, peripherals::P0_05>,
    /// P0.04 / AIN2, pad 10
    pub p0_04: Peri<'static, peripherals::P0_04>,
    /// P0.12, pad 13
    pub p0_12: Peri<'static, peripherals::P0_12>,
    /// P0.21, pad 16
    pub p0_21: Peri<'static, peripherals::P0_21>,
    /// P0.20, pad 17
    pub p0_20: Peri<'static, peripherals::P0_20>,
    /// P0.11, pad 22
    pub p0_11: Peri<'static, peripherals::P0_11>,
    /// P1.08, pad 23
    pub p1_08: Peri<'static, peripherals::P1_08>,
    /// P0.06, pad 24
    pub p0_06: Peri<'static, peripherals::P0_06>,
    /// P1.01, pad 25
    pub p1_01: Peri<'static, peripherals::P1_01>,
    /// P0.13, pad 26
    pub p0_13: Peri<'static, peripherals::P0_13>,
    /// P1.09, pad 27
    pub p1_09: Peri<'static, peripherals::P1_09>,
    /// P1.00, pad 28
    pub p1_00: Peri<'static, peripherals::P1_00>,
    /// P1.05, pad 29
    pub p1_05: Peri<'static, peripherals::P1_05>,
    /// P0.15, pad 32
    pub p0_15: Peri<'static, peripherals::P0_15>,
    /// P0.28 / AIN4, pad 33
    pub p0_28: Peri<'static, peripherals::P0_28>,
    /// P0.19, pad 34
    pub p0_19: Peri<'static, peripherals::P0_19>,
    /// P0.26, pad 37
    pub p0_26: Peri<'static, peripherals::P0_26>,
    /// P0.23, pad 39
    pub p0_23: Peri<'static, peripherals::P0_23>,
    /// P0.07, pad 40
    pub p0_07: Peri<'static, peripherals::P0_07>,
    /// P0.27, pad 41
    pub p0_27: Peri<'static, peripherals::P0_27>,
    /// P0.31 / AIN7, pad 42
    pub p0_31: Peri<'static, peripherals::P0_31>,
    /// P0.30 / AIN6, pad 43
    pub p0_30: Peri<'static, peripherals::P0_30>,
    /// P0.02 / AIN0, pad 46
    pub p0_02: Peri<'static, peripherals::P0_02>,
}

/// The peripherals that are free for the application.
pub struct Peripherals {
    /// USB device, on pads 19 (D-) and 20 (D+)
    pub usbd: Peri<'static, peripherals::USBD>,
    /// UART 0
    pub uarte0: Peri<'static, peripherals::UARTE0>,
    /// UART 1
    pub uarte1: Peri<'static, peripherals::UARTE1>,
    /// I2C 1 or SPI 1
    pub twispi1: Peri<'static, peripherals::TWISPI1>,
    /// SPI 2
    pub spi2: Peri<'static, peripherals::SPI2>,
    /// Analog to digital converter
    pub saadc: Peri<'static, peripherals::SAADC>,
    /// PWM 0
    pub pwm0: Peri<'static, peripherals::PWM0>,
    /// PWM 1
    pub pwm1: Peri<'static, peripherals::PWM1>,
    /// PWM 2
    pub pwm2: Peri<'static, peripherals::PWM2>,
    /// PWM 3
    pub pwm3: Peri<'static, peripherals::PWM3>,
    /// Timer 1
    pub timer1: Peri<'static, peripherals::TIMER1>,
    /// Timer 2
    pub timer2: Peri<'static, peripherals::TIMER2>,
    /// Timer 3
    pub timer3: Peri<'static, peripherals::TIMER3>,
    /// Timer 4
    pub timer4: Peri<'static, peripherals::TIMER4>,
    /// Real-time counter 2
    pub rtc2: Peri<'static, peripherals::RTC2>,
    /// Watchdog
    pub wdt: Peri<'static, peripherals::WDT>,
    /// Flash controller
    pub nvmc: Peri<'static, peripherals::NVMC>,
    /// Quadrature decoder
    pub qdec: Peri<'static, peripherals::QDEC>,
    /// Digital microphone interface
    pub pdm: Peri<'static, peripherals::PDM>,
    /// I2S
    pub i2s: Peri<'static, peripherals::I2S>,
    /// Event generator 0
    pub egu0: Peri<'static, peripherals::EGU0>,
    /// Event generator 1
    pub egu1: Peri<'static, peripherals::EGU1>,
    /// Event generator 2
    pub egu2: Peri<'static, peripherals::EGU2>,
    /// Event generator 3
    pub egu3: Peri<'static, peripherals::EGU3>,
    /// Event generator 4
    pub egu4: Peri<'static, peripherals::EGU4>,
    /// Event generator 5
    pub egu5: Peri<'static, peripherals::EGU5>,
    /// GPIOTE channel 0
    pub gpiote_ch0: Peri<'static, peripherals::GPIOTE_CH0>,
    /// GPIOTE channel 1
    pub gpiote_ch1: Peri<'static, peripherals::GPIOTE_CH1>,
    /// GPIOTE channel 2
    pub gpiote_ch2: Peri<'static, peripherals::GPIOTE_CH2>,
    /// GPIOTE channel 3
    pub gpiote_ch3: Peri<'static, peripherals::GPIOTE_CH3>,
    /// GPIOTE channel 4
    pub gpiote_ch4: Peri<'static, peripherals::GPIOTE_CH4>,
    /// GPIOTE channel 5
    pub gpiote_ch5: Peri<'static, peripherals::GPIOTE_CH5>,
    /// GPIOTE channel 6
    pub gpiote_ch6: Peri<'static, peripherals::GPIOTE_CH6>,
    /// GPIOTE channel 7
    pub gpiote_ch7: Peri<'static, peripherals::GPIOTE_CH7>,
    /// PPI channel 0
    pub ppi_ch0: Peri<'static, peripherals::PPI_CH0>,
    /// PPI channel 1
    pub ppi_ch1: Peri<'static, peripherals::PPI_CH1>,
    /// PPI channel 2
    pub ppi_ch2: Peri<'static, peripherals::PPI_CH2>,
    /// PPI channel 3
    pub ppi_ch3: Peri<'static, peripherals::PPI_CH3>,
    /// PPI channel 4
    pub ppi_ch4: Peri<'static, peripherals::PPI_CH4>,
    /// PPI channel 5
    pub ppi_ch5: Peri<'static, peripherals::PPI_CH5>,
    /// PPI channel 6
    pub ppi_ch6: Peri<'static, peripherals::PPI_CH6>,
    /// PPI channel 7
    pub ppi_ch7: Peri<'static, peripherals::PPI_CH7>,
    /// PPI channel 8
    pub ppi_ch8: Peri<'static, peripherals::PPI_CH8>,
    /// PPI channel 9
    pub ppi_ch9: Peri<'static, peripherals::PPI_CH9>,
    /// PPI channel 10
    pub ppi_ch10: Peri<'static, peripherals::PPI_CH10>,
    /// PPI channel 11
    pub ppi_ch11: Peri<'static, peripherals::PPI_CH11>,
    /// PPI channel 12
    pub ppi_ch12: Peri<'static, peripherals::PPI_CH12>,
    /// PPI channel 13
    pub ppi_ch13: Peri<'static, peripherals::PPI_CH13>,
    /// PPI channel 14
    pub ppi_ch14: Peri<'static, peripherals::PPI_CH14>,
    /// PPI channel 15
    pub ppi_ch15: Peri<'static, peripherals::PPI_CH15>,
    /// PPI channel 16
    pub ppi_ch16: Peri<'static, peripherals::PPI_CH16>,
    /// PPI channel group 0
    pub ppi_group0: Peri<'static, peripherals::PPI_GROUP0>,
    /// PPI channel group 1
    pub ppi_group1: Peri<'static, peripherals::PPI_GROUP1>,
    /// PPI channel group 2
    pub ppi_group2: Peri<'static, peripherals::PPI_GROUP2>,
    /// PPI channel group 3
    pub ppi_group3: Peri<'static, peripherals::PPI_GROUP3>,
    /// PPI channel group 4
    pub ppi_group4: Peri<'static, peripherals::PPI_GROUP4>,
    /// PPI channel group 5
    pub ppi_group5: Peri<'static, peripherals::PPI_GROUP5>,
}

/// The peripherals that Nordic's Bluetooth controller (`nrf-sdc` and `nrf-mpsl`) uses.
///
/// They are free for other uses in an application without Bluetooth.
pub struct BleResources {
    /// 2.4 GHz radio
    pub radio: Peri<'static, peripherals::RADIO>,
    /// Real-time counter 0
    pub rtc0: Peri<'static, peripherals::RTC0>,
    /// Timer 0
    pub timer0: Peri<'static, peripherals::TIMER0>,
    /// Temperature sensor
    pub temp: Peri<'static, peripherals::TEMP>,
    /// Random number generator
    pub rng: Peri<'static, peripherals::RNG>,
    /// PPI channel 17
    pub ppi_ch17: Peri<'static, peripherals::PPI_CH17>,
    /// PPI channel 18
    pub ppi_ch18: Peri<'static, peripherals::PPI_CH18>,
    /// PPI channel 19
    pub ppi_ch19: Peri<'static, peripherals::PPI_CH19>,
    /// PPI channel 20
    pub ppi_ch20: Peri<'static, peripherals::PPI_CH20>,
    /// PPI channel 21
    pub ppi_ch21: Peri<'static, peripherals::PPI_CH21>,
    /// PPI channel 22
    pub ppi_ch22: Peri<'static, peripherals::PPI_CH22>,
    /// PPI channel 23
    pub ppi_ch23: Peri<'static, peripherals::PPI_CH23>,
    /// PPI channel 24
    pub ppi_ch24: Peri<'static, peripherals::PPI_CH24>,
    /// PPI channel 25
    pub ppi_ch25: Peri<'static, peripherals::PPI_CH25>,
    /// PPI channel 26
    pub ppi_ch26: Peri<'static, peripherals::PPI_CH26>,
    /// PPI channel 27
    pub ppi_ch27: Peri<'static, peripherals::PPI_CH27>,
    /// PPI channel 28
    pub ppi_ch28: Peri<'static, peripherals::PPI_CH28>,
    /// PPI channel 29
    pub ppi_ch29: Peri<'static, peripherals::PPI_CH29>,
    /// PPI channel 30
    pub ppi_ch30: Peri<'static, peripherals::PPI_CH30>,
    /// PPI channel 31
    pub ppi_ch31: Peri<'static, peripherals::PPI_CH31>,
}

impl Dwm3001c {
    /// Sets up the nRF52833 and takes its peripherals.
    ///
    /// Start from [`config()`] for the settings that match the module.
    ///
    /// # Panics
    ///
    /// Panics if the peripherals were already taken, by this or by
    /// [`embassy_nrf::init`].
    pub fn new(config: Config) -> Self {
        let p = embassy_nrf::init(config);

        Self {
            uwb: UwbResources {
                spi: p.SPI3,
                sck: p.P0_03,
                mosi: p.P0_08,
                miso: p.P0_29,
                cs: p.P1_06,
                irq: p.P1_02,
                reset: p.P0_25,
            },
            accel: AccelResources {
                twi: p.TWISPI0,
                sda: p.P0_24,
                scl: p.P1_04,
                int1: p.P0_16,
            },
            ble: BleResources {
                radio: p.RADIO,
                rtc0: p.RTC0,
                timer0: p.TIMER0,
                temp: p.TEMP,
                rng: p.RNG,
                ppi_ch17: p.PPI_CH17,
                ppi_ch18: p.PPI_CH18,
                ppi_ch19: p.PPI_CH19,
                ppi_ch20: p.PPI_CH20,
                ppi_ch21: p.PPI_CH21,
                ppi_ch22: p.PPI_CH22,
                ppi_ch23: p.PPI_CH23,
                ppi_ch24: p.PPI_CH24,
                ppi_ch25: p.PPI_CH25,
                ppi_ch26: p.PPI_CH26,
                ppi_ch27: p.PPI_CH27,
                ppi_ch28: p.PPI_CH28,
                ppi_ch29: p.PPI_CH29,
                ppi_ch30: p.PPI_CH30,
                ppi_ch31: p.PPI_CH31,
            },

            pads: Pads {
                #[cfg(feature = "nfc-pins-as-gpio")]
                p0_10: p.P0_10,
                #[cfg(feature = "nfc-pins-as-gpio")]
                p0_09: p.P0_09,
                #[cfg(not(feature = "nfc-pins-as-gpio"))]
                nfct: p.NFCT,
                p0_17: p.P0_17,
                p0_14: p.P0_14,
                p0_22: p.P0_22,
                p0_05: p.P0_05,
                p0_04: p.P0_04,
                p0_12: p.P0_12,
                p0_21: p.P0_21,
                p0_20: p.P0_20,
                p0_11: p.P0_11,
                p1_08: p.P1_08,
                p0_06: p.P0_06,
                p1_01: p.P1_01,
                p0_13: p.P0_13,
                p1_09: p.P1_09,
                p1_00: p.P1_00,
                p1_05: p.P1_05,
                p0_15: p.P0_15,
                p0_28: p.P0_28,
                p0_19: p.P0_19,
                p0_26: p.P0_26,
                p0_23: p.P0_23,
                p0_07: p.P0_07,
                p0_27: p.P0_27,
                p0_31: p.P0_31,
                p0_30: p.P0_30,
                p0_02: p.P0_02,
            },
            peripherals: Peripherals {
                usbd: p.USBD,
                uarte0: p.UARTE0,
                uarte1: p.UARTE1,
                twispi1: p.TWISPI1,
                spi2: p.SPI2,
                saadc: p.SAADC,
                pwm0: p.PWM0,
                pwm1: p.PWM1,
                pwm2: p.PWM2,
                pwm3: p.PWM3,
                timer1: p.TIMER1,
                timer2: p.TIMER2,
                timer3: p.TIMER3,
                timer4: p.TIMER4,
                rtc2: p.RTC2,
                wdt: p.WDT,
                nvmc: p.NVMC,
                qdec: p.QDEC,
                pdm: p.PDM,
                i2s: p.I2S,
                egu0: p.EGU0,
                egu1: p.EGU1,
                egu2: p.EGU2,
                egu3: p.EGU3,
                egu4: p.EGU4,
                egu5: p.EGU5,
                gpiote_ch0: p.GPIOTE_CH0,
                gpiote_ch1: p.GPIOTE_CH1,
                gpiote_ch2: p.GPIOTE_CH2,
                gpiote_ch3: p.GPIOTE_CH3,
                gpiote_ch4: p.GPIOTE_CH4,
                gpiote_ch5: p.GPIOTE_CH5,
                gpiote_ch6: p.GPIOTE_CH6,
                gpiote_ch7: p.GPIOTE_CH7,
                ppi_ch0: p.PPI_CH0,
                ppi_ch1: p.PPI_CH1,
                ppi_ch2: p.PPI_CH2,
                ppi_ch3: p.PPI_CH3,
                ppi_ch4: p.PPI_CH4,
                ppi_ch5: p.PPI_CH5,
                ppi_ch6: p.PPI_CH6,
                ppi_ch7: p.PPI_CH7,
                ppi_ch8: p.PPI_CH8,
                ppi_ch9: p.PPI_CH9,
                ppi_ch10: p.PPI_CH10,
                ppi_ch11: p.PPI_CH11,
                ppi_ch12: p.PPI_CH12,
                ppi_ch13: p.PPI_CH13,
                ppi_ch14: p.PPI_CH14,
                ppi_ch15: p.PPI_CH15,
                ppi_ch16: p.PPI_CH16,
                ppi_group0: p.PPI_GROUP0,
                ppi_group1: p.PPI_GROUP1,
                ppi_group2: p.PPI_GROUP2,
                ppi_group3: p.PPI_GROUP3,
                ppi_group4: p.PPI_GROUP4,
                ppi_group5: p.PPI_GROUP5,
            },
        }
    }
}
