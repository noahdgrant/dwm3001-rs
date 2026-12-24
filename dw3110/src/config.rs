//! Radio settings. Both ends of a link need the same ones.

use core::time::Duration;

use crate::regs::{otp, status, sys_cfg};
use crate::{Address, Ticks};

/// One period of the 499.2 MHz that all durations are a multiple of, in ticks.
const CHIP: u64 = 128;
/// Chips in a symbol of the preamble and the start-of-frame delimiter.
const PREAMBLE_SYMBOL: u64 = 508;
/// Chips in a unit of the STS, and in the gaps before and after it.
const STS_UNIT: u64 = 512;
/// Bits in the PHY header, with the two that flush the encoder.
const HEADER_BITS: u64 = 21;

/// Radio settings.
///
/// Everything except [`address`](Self::address), [`tx_power`](Self::tx_power) and
/// [`antenna_delay`](Self::antenna_delay) must match on both ends of a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Radio channel.
    pub channel: Channel,
    /// Preamble code. Links with different codes barely hear each other.
    pub preamble_code: PreambleCode,
    /// Preamble length. Longer reaches further and takes longer to send.
    pub preamble_length: PreambleLength,
    /// Start-of-frame delimiter.
    pub sfd: Sfd,
    /// Data rate.
    pub data_rate: DataRate,
    /// Send the PHY header at 6.8 Mb/s too, when that is the data rate. Off is
    /// what the 802.15.4 standard asks for.
    pub fast_header: bool,
    /// Allow 1021 bytes in a frame instead of 125. This is not part of the
    /// 802.15.4 UWB standard.
    pub extended_frames: bool,
    /// Save power while waiting for a frame: listen for a moment, pause for this
    /// many microseconds, and so on (SNIFF mode). Zero listens all the time.
    ///
    /// [`receive`](crate::Dw3110::receive) and
    /// [`receive_until`](crate::Dw3110::receive_until) do this.
    /// [`transmit_then_receive`](crate::Dw3110::transmit_then_receive) always
    /// listens all the time, because its answer comes soon. So does `receive` with a
    /// [`Timeout::start`](crate::Timeout::start).
    ///
    /// The receiver has to catch the preamble in one of those moments, so the
    /// pause depends on the sender's
    /// [`preamble_length`](Self::preamble_length). With a good signal, no frames
    /// were lost in our tests with a pause of up to 16 µs for 64 symbols, 64 µs
    /// for 128, 180 µs for 256, and 250 µs for 512 and more. With a weak signal,
    /// expect to lose frames sooner.
    ///
    /// The chip listens for about 33 µs at a time, or 130 µs if the preamble is
    /// 1024 symbols or longer.
    pub sniff_off_micros: u8,
    /// Add a scrambled timestamp sequence (STS) of this length to every frame,
    /// and take receive times from it: see [`Dw3110::set_sts`](crate::Dw3110::set_sts).
    ///
    /// The chip can also compare the STS with the preamble. This driver turns those
    /// two checks off, as Qorvo's does. In our tests they rejected up to 34 % of the
    /// good frames with a [`preamble_length`](Self::preamble_length) of 64 symbols,
    /// and 1 % with 512. Without them it was less than 0.1 %, and every frame with a
    /// wrong key or nonce was still rejected. The checks do catch a wrong time now
    /// and then: two in 100,000 frames, both on channel 5. So do not rely on a single
    /// measurement.
    pub sts: Option<StsLength>,
    /// The address of this board. With one, the chip ignores frames for other
    /// boards by itself, and keeps listening. It ignores damaged frames as well,
    /// because it cannot tell who they are for. Rarely, a damaged frame makes the
    /// chip start the receive timeout again.
    ///
    /// It then only receives payloads that start with a [`Header`](crate::Header)
    /// for this address, or for [`BROADCAST`](crate::BROADCAST). See also
    /// [`set_frame_types`](crate::Dw3110::set_frame_types) and
    /// [`set_long_address`](crate::Dw3110::set_long_address). It checks neither
    /// who sent a frame nor whether that is true, so this does not replace
    /// [authentication](crate#secure-ranging).
    pub address: Option<Address>,
    /// Transmit power.
    pub tx_power: TxPower,
    /// Antenna delay.
    pub antenna_delay: AntennaDelay,
}

/// Radio channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Channel {
    /// 6489.6 MHz.
    ///
    /// Wi-Fi in the 6 GHz band (Wi-Fi 6E and 7) uses the same frequencies, so expect
    /// to lose some frames near an access point. In one of our tests that was 0.7 %,
    /// most of them exactly as far apart as Wi-Fi beacons. On channel 9, right before
    /// and after, it was below 0.1 %.
    Ch5,
    /// 7987.2 MHz, which is above the Wi-Fi bands.
    #[default]
    Ch9,
}

/// Preamble code, for a 64 MHz pulse repetition frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum PreambleCode {
    /// Code 9.
    #[default]
    Code9 = 9,
    /// Code 10.
    Code10 = 10,
    /// Code 11.
    Code11 = 11,
    /// Code 12.
    Code12 = 12,
}

/// Preamble length in symbols of about 1 µs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u16)]
pub enum PreambleLength {
    /// 64 symbols.
    #[default]
    Symbols64 = 64,
    /// 128 symbols.
    Symbols128 = 128,
    /// 256 symbols.
    Symbols256 = 256,
    /// 512 symbols.
    Symbols512 = 512,
    /// 1024 symbols.
    Symbols1024 = 1024,
    /// 1536 symbols.
    Symbols1536 = 1536,
    /// 2048 symbols.
    Symbols2048 = 2048,
    /// 4096 symbols.
    Symbols4096 = 4096,
}

/// Start-of-frame delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Sfd {
    /// 802.15.4a, 8 symbols.
    Ieee802154a = 0,
    /// Decawave's own, 8 symbols.
    Decawave8 = 1,
    /// Decawave's own, 16 symbols.
    Decawave16 = 2,
    /// 802.15.4z, 8 symbols.
    #[default]
    Ieee802154z = 3,
}

/// Data rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum DataRate {
    /// 850 kb/s.
    Kbps850 = 0,
    /// 6.81 Mb/s.
    #[default]
    Mbps6_8 = 1,
}

/// Length of the scrambled timestamp sequence (STS), in units of about 1 µs.
/// Longer reaches further and takes longer to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u16)]
pub enum StsLength {
    /// 32 units.
    Units32 = 32,
    /// 64 units, the length that 802.15.4z requires every device to support.
    #[default]
    Units64 = 64,
    /// 128 units.
    Units128 = 128,
    /// 256 units.
    Units256 = 256,
    /// 512 units.
    Units512 = 512,
    /// 1024 units.
    Units1024 = 1024,
}

/// Transmit power.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TxPower {
    /// The value the module maker stored in the chip, or the chip's reset value
    /// if there is none.
    #[default]
    Factory,
    /// A value for the TX_POWER register. You are responsible for staying within
    /// the limits of your region.
    Register(u32),
}

/// The time a signal takes between the chip and the antenna, in ticks of about
/// 15.65 ps. Ranging needs it: 1 tick too few adds about 5 mm.
///
/// To measure it, see
/// [`ranging::antenna_delay_error`](crate::ranging::antenna_delay_error).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum AntennaDelay {
    /// The values the module maker stored in the chip, or Qorvo's default of
    /// 16390 if there are none.
    #[default]
    Factory,
    /// Delays that you measured.
    Ticks {
        /// Transmit delay.
        tx: u16,
        /// Receive delay.
        rx: u16,
    },
}

/// Preamble acquisition chunk.
#[derive(Clone, Copy)]
struct Pac {
    symbols: u16,
    code: u16,
}

impl Config {
    /// The longest payload that fits in a frame, without the checksum.
    pub const fn max_payload(&self) -> usize {
        if self.extended_frames { 1021 } else { 125 }
    }

    /// How long the preamble and the start-of-frame delimiter take.
    ///
    /// The [`Instant`](crate::Instant) of a sent or received frame is when they end,
    /// so a frame is on the air this much earlier.
    pub const fn preamble_time(&self) -> Ticks {
        let symbols = self.preamble_length as u64 + self.sfd.symbols() as u64;
        Ticks::new(symbols * PREAMBLE_SYMBOL * CHIP)
    }

    /// How long a whole frame with `payload` bytes takes, from the start of its
    /// preamble to its end.
    ///
    /// ```
    /// use core::time::Duration;
    /// use dw3110::{Config, PreambleLength, Ticks};
    ///
    /// let config = Config::default();
    /// assert_eq!(Duration::from(config.frame_time(10)).as_micros(), 113);
    ///
    /// // An answer of ten bytes that is sent 1 ms after the question arrived is over
    /// // within this time after the end of the question.
    /// let timeout = Duration::from(Ticks::from_micros(1000) + config.frame_time(10));
    /// # assert_eq!(timeout.as_micros(), 1113);
    /// ```
    pub const fn frame_time(&self, payload: usize) -> Ticks {
        // Bits last as long as in the manual's 850 kb/s and 6.8 Mb/s, plus the error
        // correction: 48 bits for every 330 or less (section 2.7).
        let data_bit = self.data_rate.chips_per_bit();
        let header_bit = if self.fast_header {
            data_bit
        } else {
            DataRate::Kbps850.chips_per_bit()
        };
        let bits = (payload as u64 + 2) * 8;
        let bits = bits + bits.div_ceil(330) * 48;
        let chips = self.sts_chips() + HEADER_BITS * header_bit + bits * data_bit;
        Ticks::new(self.preamble_time().get() + chips * CHIP)
    }

    /// How long a frame without data takes, as sent by
    /// [`transmit_sts`](crate::Dw3110::transmit_sts). [`sts`](Self::sts) must be on.
    ///
    /// ```
    /// use core::time::Duration;
    /// use dw3110::{Config, StsLength};
    ///
    /// let config = Config {
    ///     sts: Some(StsLength::Units64),
    ///     ..Config::default()
    /// };
    /// assert_eq!(Duration::from(config.sts_frame_time()).as_micros(), 140);
    /// assert_eq!(Duration::from(config.frame_time(0)).as_micros(), 170);
    /// ```
    pub const fn sts_frame_time(&self) -> Ticks {
        Ticks::new(self.preamble_time().get() + self.sts_chips() * CHIP)
    }

    /// The length of the STS with its gaps.
    const fn sts_chips(&self) -> u64 {
        match self.sts {
            Some(length) => (length as u64 + 2) * STS_UNIT,
            None => 0,
        }
    }

    /// SYS_CFG without a receive timeout, for frames with data.
    pub(crate) fn sys_cfg(&self) -> u32 {
        let mut value = sys_cfg::DISABLE_DOUBLE_BUFFER | sys_cfg::TIMESTAMP_FROM_PREAMBLE;
        if self.extended_frames {
            value |= sys_cfg::EXTENDED_FRAMES;
        }
        if self.fast_header {
            value |= sys_cfg::FAST_PHR;
        }
        if self.address.is_some() {
            value |= sys_cfg::FRAME_FILTER | sys_cfg::KEEP_LISTENING;
        }
        if self.sts.is_some() {
            value |= sys_cfg::TIMESTAMP_FROM_STS | sys_cfg::STS_BEFORE_HEADER;
        }
        value
    }

    /// Like [`sys_cfg`](Self::sys_cfg), for frames without data. Those have no
    /// address to filter by.
    pub(crate) fn sys_cfg_sts_only(&self) -> u32 {
        self.sys_cfg() & !(sys_cfg::FRAME_FILTER | sys_cfg::KEEP_LISTENING) | sys_cfg::STS_ONLY
    }

    /// The events that end a reception of a frame with data.
    pub(crate) fn rx_events(&self) -> u32 {
        // The chip also reports a checksum error for a frame that is for another
        // board and has nothing after its header.
        match self.address {
            Some(_) => status::RX_GOOD | status::RX_TIMEOUT | status::PREAMBLE_TIMEOUT,
            None => status::RX_ENDED,
        }
    }

    pub(crate) fn chan_ctrl(&self) -> u16 {
        let code = self.preamble_code as u16;
        let channel = match self.channel {
            Channel::Ch5 => 0,
            Channel::Ch9 => 1,
        };
        code << 8 | code << 3 | (self.sfd as u16) << 1 | channel
    }

    /// TX_FCTRL for a frame of `length` bytes, counting the checksum.
    pub(crate) fn tx_fctrl(&self, length: u16) -> u32 {
        let preamble = match self.preamble_length {
            PreambleLength::Symbols64 => 0b0001,
            PreambleLength::Symbols128 => 0b0101,
            PreambleLength::Symbols256 => 0b1001,
            PreambleLength::Symbols512 => 0b1101,
            PreambleLength::Symbols1024 => 0b0010,
            PreambleLength::Symbols1536 => 0b0110,
            PreambleLength::Symbols2048 => 0b1010,
            PreambleLength::Symbols4096 => 0b0011,
        };
        preamble << 12 | (self.data_rate as u32) << 10 | u32::from(length)
    }

    fn pac(&self) -> Pac {
        let (symbols, code) = match (self.preamble_length as u16, self.data_rate) {
            (1024.., _) => (32, 2),
            (128.., DataRate::Kbps850) => (16, 1),
            _ => (8, 0),
        };
        Pac { symbols, code }
    }

    /// PRE_TOC: a time in preamble acquisition chunks, rounded up. `None` means that
    /// it does not fit.
    pub(crate) fn preamble_timeout(&self, time: Duration) -> Option<u16> {
        // A symbol is 508 periods of 499.2 MHz.
        let chunk = 5_080_000 * u128::from(self.pac().symbols);
        let chunks = time.as_nanos().checked_mul(4992)?.div_ceil(chunk).max(1);
        u16::try_from(chunks).ok()
    }

    pub(crate) fn pac_code(&self) -> u16 {
        self.pac().code
    }

    /// How many symbols to look for the SFD (section 8.2.7.2).
    pub(crate) fn sfd_timeout(&self) -> u16 {
        self.preamble_length as u16 + 1 + self.sfd.symbols() - self.pac().symbols
    }

    /// Whether the chip's receiver settings for long preambles fit better.
    pub(crate) fn long_preamble(&self) -> bool {
        self.preamble_length as u16 >= 256
    }
}

impl Sfd {
    const fn symbols(self) -> u16 {
        match self {
            Sfd::Decawave16 => 16,
            _ => 8,
        }
    }
}

impl DataRate {
    const fn chips_per_bit(self) -> u64 {
        match self {
            DataRate::Kbps850 => 512,
            DataRate::Mbps6_8 => 64,
        }
    }
}

impl StsLength {
    /// CPS_LEN: the length in blocks of 8, minus one.
    pub(crate) fn code(self) -> u8 {
        (self as u16 / 8 - 1) as u8
    }

    /// STS_MNTH: 12 for 64 units, and √2 times as much for each doubling
    /// (section 8.2.13.39).
    pub(crate) fn minimum_threshold(self) -> u8 {
        match self {
            StsLength::Units32 => 8,
            StsLength::Units64 => 12,
            StsLength::Units128 => 17,
            StsLength::Units256 => 24,
            StsLength::Units512 => 34,
            StsLength::Units1024 => 48,
        }
    }

    /// Whether the chip received enough of the sequence to trust the time, which
    /// takes 60 % of its length (section 6). `status` is the STS_STS register.
    pub(crate) fn good_quality(self, status: u16) -> bool {
        // Twelve bits. The sequence can also match less than not at all, so the
        // top one is the sign.
        let quality = (status << 4) as i16 >> 4;
        i32::from(quality) * 10 >= i32::from(self as u16) * 6
    }
}

impl Channel {
    pub(crate) fn rf_tx_ctrl_2(self) -> u32 {
        match self {
            Channel::Ch5 => 0x1c07_1134,
            Channel::Ch9 => 0x1c01_0034,
        }
    }

    /// RF_ENABLE and RF_CTRL_MASK to keep the transmitter on (table 29).
    pub(crate) fn transmitter_blocks(self) -> u32 {
        match self {
            Channel::Ch5 => 0x0200_3c00,
            Channel::Ch9 => 0x0200_1c00,
        }
    }

    pub(crate) fn pll_cfg(self) -> u16 {
        match self {
            Channel::Ch5 => 0x1f3c,
            Channel::Ch9 => 0x0f3c,
        }
    }

    /// For another try if the PLL did not lock. These are not in the manual.
    pub(crate) fn pll_cfg_retry(self) -> u16 {
        match self {
            Channel::Ch5 => 0x1f39,
            Channel::Ch9 => 0x0f39,
        }
    }

    /// Receiver gain table (table 24).
    pub(crate) fn gain_table(self) -> [u32; 7] {
        match self {
            Channel::Ch5 => [
                0x1c0fd, 0x1c43e, 0x1c6be, 0x1c77e, 0x1cf36, 0x1cfb5, 0x1cff5,
            ],
            Channel::Ch9 => [
                0x2a8fe, 0x2ac36, 0x2a5fe, 0x2af3e, 0x2af7d, 0x2afb5, 0x2afb5,
            ],
        }
    }

    pub(crate) fn tx_power_address(self) -> u16 {
        match self {
            Channel::Ch5 => otp::TX_POWER_CH5,
            Channel::Ch9 => otp::TX_POWER_CH9,
        }
    }

    pub(crate) fn antenna_delay_address(self) -> u16 {
        match self {
            Channel::Ch5 => otp::ANTENNA_DELAY_CH5,
            Channel::Ch9 => otp::ANTENNA_DELAY_CH9,
        }
    }
}
