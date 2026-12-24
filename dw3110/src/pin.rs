/// One of the chip's GPIO pins. A DWM3001C brings out all of these except
/// [`Gpio4`](Self::Gpio4), as DW_GP0 to DW_GP6.
///
/// A pin gives at most 0.8 mA, so an LED needs a transistor or a low current.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Pin {
    /// Its signal goes high for a moment when a good frame came in.
    Gpio0 = 0,
    /// Its signal goes high for a moment when a frame starts, after the preamble.
    Gpio1 = 1,
    /// Its signal is high while the chip listens, and for a moment after.
    Gpio2 = 2,
    /// Its signal goes high for a moment when a frame was sent.
    Gpio3 = 3,
    /// Its signal turns on an external power amplifier.
    Gpio4 = 4,
    /// Its signal is high while the chip sends. Together with [`Gpio6`](Self::Gpio6),
    /// it sets the SPI mode when the chip starts, so do not pull it high from outside.
    Gpio5 = 5,
    /// Its signal is high while the chip receives. See [`Gpio5`](Self::Gpio5).
    Gpio6 = 6,
}

/// What a [`Pin`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PinMode {
    /// Read it with [`pin_is_high`](crate::Dw3110::pin_is_high). This is what every pin
    /// does after a reset.
    Input,
    /// Keep it low.
    Low,
    /// Keep it high.
    High,
    /// Show what the radio does. What that means depends on the [`Pin`]. The
    /// "moments" are about 40 ms, long enough to see on an LED.
    Signal,
}
