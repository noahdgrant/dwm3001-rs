#![no_std]
#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

use dwm3001c::embassy_nrf::Peri;
use dwm3001c::embassy_nrf::gpio::{Input, Level, Output, OutputDrive, Pin, Pull};
use dwm3001c::embassy_nrf::interrupt::typelevel::Binding;
use dwm3001c::embassy_nrf::peripherals;
use dwm3001c::embassy_nrf::uarte::{self, Baudrate, Uarte};

use dwm3001c::Dwm3001c;
use dwm3001c::accel::AccelResources;
use dwm3001c::uwb::UwbResources;

pub use dwm3001c;
pub use dwm3001c::{BleResources, Config, Peripherals, config, embassy_nrf};

/// The peripherals and pins of the DWM3001CDK.
///
/// SW1 is the reset button, and the DW3110 drives D13 through its own GPIOs, so neither
/// is here.
pub struct Dwm3001cdk {
    /// The user LEDs
    pub leds: Leds,
    /// The user button, SW2
    pub sw2: Button,
    /// The serial port to the J-Link's USB connector
    pub vcom: VcomPins,
    /// The Raspberry Pi header, J10
    pub header: HeaderPins,
    /// The module's other pins
    pub pins: ModulePins,

    /// The DW3110 UWB transceiver
    pub uwb: UwbResources,
    /// The LIS2DH12 accelerometer
    pub accel: AccelResources,
    /// The peripherals that Nordic's Bluetooth controller uses
    pub ble: BleResources,
    /// The peripherals that nothing on the board needs
    pub peripherals: Peripherals,
}

impl Dwm3001cdk {
    /// Sets up the nRF52833 and takes the board's peripherals, with the LEDs off.
    ///
    /// Start from [`config()`] for the settings that match the module.
    ///
    /// # Panics
    ///
    /// Panics if the peripherals were already taken.
    pub fn new(config: Config) -> Self {
        let module = Dwm3001c::new(config);
        let pads = module.pads;

        Self {
            leds: Leds {
                d9: Led::new(pads.p0_04),
                d10: Led::new(pads.p0_05),
                d11: Led::new(pads.p0_22),
                d12: Led::new(pads.p0_14),
            },
            sw2: Button(Input::new(pads.p0_02, Pull::Up)),
            vcom: VcomPins {
                tx: pads.p0_19,
                rx: pads.p0_15,
            },
            header: HeaderPins {
                sda: pads.p0_26,
                scl: pads.p0_23,
                gpio: pads.p0_28,
                mosi: pads.p0_27,
                miso: pads.p0_07,
                sck: pads.p0_31,
                cs: pads.p0_30,
            },
            pins: ModulePins {
                #[cfg(feature = "nfc-pins-as-gpio")]
                p0_09: pads.p0_09,
                #[cfg(feature = "nfc-pins-as-gpio")]
                p0_10: pads.p0_10,
                p0_06: pads.p0_06,
                p0_11: pads.p0_11,
                p0_12: pads.p0_12,
                p0_13: pads.p0_13,
                p0_17: pads.p0_17,
                p0_20: pads.p0_20,
                p0_21: pads.p0_21,
                p1_00: pads.p1_00,
                p1_01: pads.p1_01,
                p1_05: pads.p1_05,
                p1_08: pads.p1_08,
                p1_09: pads.p1_09,
            },
            uwb: module.uwb,
            accel: module.accel,
            ble: module.ble,
            peripherals: module.peripherals,
        }
    }
}

/// The user LEDs, named after their designators on the board.
pub struct Leds {
    /// Green, P0.04
    pub d9: Led,
    /// Blue, P0.05
    pub d10: Led,
    /// Red, P0.22
    pub d11: Led,
    /// Red, P0.14
    pub d12: Led,
}

/// An LED that lights while its pin is low.
pub struct Led(Output<'static>);

impl Led {
    fn new(pin: Peri<'static, impl Pin>) -> Self {
        Self(Output::new(pin, Level::High, OutputDrive::Standard))
    }

    /// Turns the LED on.
    pub fn on(&mut self) {
        self.0.set_low();
    }

    /// Turns the LED off.
    pub fn off(&mut self) {
        self.0.set_high();
    }

    /// Switches the LED over.
    pub fn toggle(&mut self) {
        self.0.toggle();
    }

    /// Whether the LED is on.
    pub fn is_on(&self) -> bool {
        self.0.is_set_low()
    }
}

/// A button that pulls its pin low while pressed. It is not debounced.
pub struct Button(Input<'static>);

impl Button {
    /// Whether the button is pressed.
    pub fn is_pressed(&self) -> bool {
        self.0.is_low()
    }

    /// Waits until the button is pressed. Returns at once if it already is.
    pub async fn wait_for_press(&mut self) {
        self.0.wait_for_low().await;
    }

    /// Waits until the button is released. Returns at once if it already is.
    pub async fn wait_for_release(&mut self) {
        self.0.wait_for_high().await;
    }
}

/// The UART to the J-Link, which shows up as a serial port on the J-Link's USB
/// connector.
///
/// The Raspberry Pi header has the same two signals, on J10 pins 8 and 10.
pub struct VcomPins {
    /// Module to host. J10 pin 10.
    pub tx: Peri<'static, peripherals::P0_19>,
    /// Host to module. J10 pin 8.
    pub rx: Peri<'static, peripherals::P0_15>,
}

impl VcomPins {
    /// Sets up the serial port at 115200 baud, 8N1.
    ///
    /// Either of [`Peripherals::uarte0`] and [`Peripherals::uarte1`] will do.
    pub fn into_uarte<T: uarte::Instance>(
        self,
        uarte: Peri<'static, T>,
        irqs: impl Binding<T::Interrupt, uarte::InterruptHandler<T>> + 'static,
    ) -> Uarte<'static> {
        let mut config = uarte::Config::default();
        config.baudrate = Baudrate::Baud115200;
        Uarte::new(uarte, self.rx, self.tx, irqs, config)
    }
}

/// The pins on the Raspberry Pi header, J10, other than the UART in [`VcomPins`].
pub struct HeaderPins {
    /// SDA_RPI, J10 pin 3
    pub sda: Peri<'static, peripherals::P0_26>,
    /// SCL_RPI, J10 pin 5
    pub scl: Peri<'static, peripherals::P0_23>,
    /// GPIO_RPI, J10 pin 15
    pub gpio: Peri<'static, peripherals::P0_28>,
    /// SPI1_MOSI, J10 pin 19
    pub mosi: Peri<'static, peripherals::P0_27>,
    /// SPI1_MISO, J10 pin 21
    pub miso: Peri<'static, peripherals::P0_07>,
    /// SPI1_CLK, J10 pin 23
    pub sck: Peri<'static, peripherals::P0_31>,
    /// CS_RPI, J10 pin 24
    pub cs: Peri<'static, peripherals::P0_30>,
}

/// The module pins that the kit's quick start guide gives no function.
#[allow(missing_docs)]
pub struct ModulePins {
    #[cfg(feature = "nfc-pins-as-gpio")]
    pub p0_09: Peri<'static, peripherals::P0_09>,
    #[cfg(feature = "nfc-pins-as-gpio")]
    pub p0_10: Peri<'static, peripherals::P0_10>,
    pub p0_06: Peri<'static, peripherals::P0_06>,
    pub p0_11: Peri<'static, peripherals::P0_11>,
    pub p0_12: Peri<'static, peripherals::P0_12>,
    pub p0_13: Peri<'static, peripherals::P0_13>,
    pub p0_17: Peri<'static, peripherals::P0_17>,
    pub p0_20: Peri<'static, peripherals::P0_20>,
    pub p0_21: Peri<'static, peripherals::P0_21>,
    pub p1_00: Peri<'static, peripherals::P1_00>,
    pub p1_01: Peri<'static, peripherals::P1_01>,
    pub p1_05: Peri<'static, peripherals::P1_05>,
    pub p1_08: Peri<'static, peripherals::P1_08>,
    pub p1_09: Peri<'static, peripherals::P1_09>,
}
