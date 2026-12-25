//! The DW3110 UWB transceiver, on SPIM3.
//!
//! This module does the board-level part: the bus, the interrupt line and the
//! reset line. [`UwbSpi`] implements both the blocking `embedded-hal` and the
//! async `embedded-hal-async` `SpiDevice` traits, so it works with either kind of
//! driver, such as the async `dw3110`.
//!
//! The DW3110's WAKEUP pin is tied to ground inside the module. [`wake_up`] and
//! [`wake_up_blocking`] wake the chip through its chip select instead.

use embassy_nrf::gpio::{Input, Level, Output, OutputDrive, Pull};
use embassy_nrf::interrupt::typelevel::{Binding, SPIM3};
use embassy_nrf::peripherals::{P0_03, P0_08, P0_25, P0_29, P1_02, P1_06, SPI3};
use embassy_nrf::spim::{self, Spim};
use embassy_nrf::{Peri, pac};
use embassy_time::{Delay, Duration, Timer, block_for};
use embedded_hal::spi::Operation;
use embedded_hal_bus::spi::ExclusiveDevice;

pub use embassy_nrf::spim::Frequency;

/// The DW3110 as an SPI device.
pub type UwbSpi = ExclusiveDevice<Spim<'static>, Output<'static>, Delay>;

/// How long the reset line is held low.
const RESET_HOLD: Duration = Duration::from_millis(1);
/// How long the DW3110 gets to start its oscillator and reach INIT_RC.
const START_UP: Duration = Duration::from_millis(5);
/// How long chip select is held low to wake the DW3110.
const WAKE_UP_NS: u32 = 500_000;
/// When SPIM3 samples a bit, in steps of 15.6 ns after the clock edge.
///
/// At 32 MHz, 0 and 3 do not work at all. The chip starts with 2, which mostly works. But
/// when the high-frequency clock changes between the crystal and the internal oscillator,
/// which a Bluetooth controller does all the time, some bits come from the next one.
const RX_DELAY: u8 = 1;

/// The nRF52833 resources wired to the DW3110.
pub struct UwbResources {
    /// SPI peripheral.
    pub spi: Peri<'static, SPI3>,
    /// SPICLK
    pub sck: Peri<'static, P0_03>,
    /// SPIMOSI
    pub mosi: Peri<'static, P0_08>,
    /// SPIMISO
    pub miso: Peri<'static, P0_29>,
    /// SPICSn, active low
    pub cs: Peri<'static, P1_06>,
    /// IRQ, active high
    pub irq: Peri<'static, P1_02>,
    /// RSTn, active low
    pub reset: Peri<'static, P0_25>,
}

impl UwbResources {
    /// Sets up the bus and the control lines.
    ///
    /// The DW3110 takes up to 38 MHz, but at most 7 MHz while it starts up. A
    /// driver that waits for the chip to be ready, like `dw3110`, can use
    /// [`Frequency::M32`]. Use [`Frequency::M4`] if yours does not.
    pub fn into_uwb(
        self,
        irqs: impl Binding<SPIM3, spim::InterruptHandler<SPI3>> + 'static,
        frequency: Frequency,
    ) -> Uwb {
        let mut config = spim::Config::default();
        config.frequency = frequency;
        let cs = Output::new(self.cs, Level::High, OutputDrive::Standard);
        let mut bus = Spim::new(self.spi, irqs, self.sck, self.miso, self.mosi, config);
        pac::SPIM3
            .iftiming()
            .rxdelay()
            .write(|w| w.set_rxdelay(RX_DELAY));
        // If the processor sleeps before the first transfer, SPIM3 only reads zeros from
        // then on. We found this in tests. It only happens when no debugger was connected
        // since power-up. Chip select is high, so the DW3110 ignores this byte.
        let _ = bus.blocking_write(&[0]);
        let Ok(spi) = ExclusiveDevice::new(bus, cs, Delay);

        Uwb {
            spi,
            // The DW3110 does not drive the line while it sleeps.
            irq: Input::new(self.irq, Pull::Down),
            reset: UwbReset(Output::new(
                self.reset,
                Level::High,
                OutputDrive::Standard0Disconnect1,
            )),
        }
    }
}

/// The DW3110, ready to hand to a driver.
pub struct Uwb {
    /// The SPI device.
    pub spi: UwbSpi,
    /// The interrupt line, active high.
    pub irq: Input<'static>,
    /// The reset line.
    pub reset: UwbReset,
}

/// The DW3110's reset line.
///
/// The DW3110 drives this line itself, so it is only ever pulled low or released.
pub struct UwbReset(Output<'static>);

impl UwbReset {
    /// Resets the DW3110 and waits until it is ready for SPI.
    pub async fn reset(&mut self) {
        self.hold();
        Timer::after(RESET_HOLD).await;
        self.release();
        Timer::after(START_UP).await;
    }

    /// Like [`reset`](Self::reset), but blocks.
    pub fn reset_blocking(&mut self) {
        self.hold();
        block_for(RESET_HOLD);
        self.release();
        block_for(START_UP);
    }

    /// Holds the DW3110 in reset.
    pub fn hold(&mut self) {
        self.0.set_low();
    }

    /// Lets the DW3110 out of reset. It takes a few milliseconds to start.
    pub fn release(&mut self) {
        self.0.set_high();
    }
}

/// Wakes the DW3110 from SLEEP or DEEPSLEEP and waits for it to start.
///
/// The chip must have been put to sleep with wake-up on chip select enabled.
pub async fn wake_up<S: embedded_hal_async::spi::SpiDevice>(spi: &mut S) -> Result<(), S::Error> {
    spi.transaction(&mut [Operation::DelayNs(WAKE_UP_NS)])
        .await?;
    Timer::after(START_UP).await;
    Ok(())
}

/// Like [`wake_up`], but blocks.
pub fn wake_up_blocking<S: embedded_hal::spi::SpiDevice>(spi: &mut S) -> Result<(), S::Error> {
    spi.transaction(&mut [Operation::DelayNs(WAKE_UP_NS)])?;
    block_for(START_UP);
    Ok(())
}
