//! Registers, from the DW3000 User Manual, chapter 8.

/// A place in the register map: register file and byte offset.
#[derive(Clone, Copy)]
pub struct Reg(pub u8, pub u8);

impl Reg {
    /// Panics if the file or the offset does not fit in the header.
    pub const fn checked(file: u8, offset: u8) -> Self {
        assert!(file <= 0x1f, "there is no such register file");
        assert!(offset <= 0x7f, "the offset is too high");
        Reg(file, offset)
    }

    /// The same register file, further in.
    pub const fn plus(self, offset: u8) -> Self {
        Self::checked(self.0, self.1 + offset)
    }

    /// The two header bytes that start a read or write of this register
    /// (section 2.3.1.2, "full addressed transaction").
    pub const fn header(self, write: bool) -> [u8; 2] {
        let Reg(file, offset) = self;
        [
            (write as u8) << 7 | 1 << 6 | file << 1 | offset >> 6,
            (offset & 0x3f) << 2,
        ]
    }
}

/// Fast commands (chapter 9).
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Command {
    Off = 0x00,
    Tx = 0x01,
    Rx = 0x02,
    DelayedTx = 0x03,
    DelayedRx = 0x04,
    TxIfClear = 0x0b,
    TxThenRx = 0x0c,
    DelayedTxThenRx = 0x0d,
    /// The buffer that the processor read last is free again.
    FreeBuffer = 0x13,
}

impl Command {
    /// The single byte that issues this command.
    pub const fn header(self) -> [u8; 1] {
        [0x81 | (self as u8) << 1]
    }
}

pub const DEV_ID: Reg = Reg(0x00, 0x00);
/// The 64-bit address.
pub const EUI_64: Reg = Reg(0x00, 0x04);
/// The network in the high half, the address in the low half.
pub const PANADR: Reg = Reg(0x00, 0x0c);
pub const SYS_CFG: Reg = Reg(0x00, 0x10);
/// The checksum of the last read.
pub const SPI_RD_CRC: Reg = Reg(0x00, 0x18);
/// The frame types that the filter lets through: a bit for each number.
pub const FF_CFG: Reg = Reg(0x00, 0x14);
pub const SYS_TIME: Reg = Reg(0x00, 0x1c);
pub const TX_FCTRL: Reg = Reg(0x00, 0x24);
pub const DX_TIME: Reg = Reg(0x00, 0x2c);
pub const RX_FWTO: Reg = Reg(0x00, 0x34);
pub const SYS_ENABLE: Reg = Reg(0x00, 0x3c);
/// The bits from 32 on.
pub const SYS_STATUS_HIGH: Reg = Reg(0x00, 0x48);
pub const SYS_STATUS: Reg = Reg(0x00, 0x44);
pub const RX_FINFO: Reg = Reg(0x00, 0x4c);
pub const TX_TIME: Reg = Reg(0x00, 0x74);
pub const TX_ANTD: Reg = Reg(0x01, 0x04);
/// ACK_TIM: how many preamble symbols to wait before an acknowledgement.
pub const ACK_TIM: Reg = Reg(0x01, 0x0b);
/// Four bits for each receive buffer: see [`rdb_status`].
pub const RDB_STATUS: Reg = Reg(0x01, 0x24);
pub const TX_POWER: Reg = Reg(0x01, 0x0c);
pub const CHAN_CTRL: Reg = Reg(0x01, 0x14);
pub const AES_CFG: Reg = Reg(0x01, 0x30);
/// For DMA_CFG: from the transmit buffer into the first receive buffer.
pub const DMA_TX_TO_RX_BUFFER: u32 = 3 | 1 << 13;
pub const AES_STS: Reg = Reg(0x01, 0x50);
pub const AES_KEY: Reg = Reg(0x01, 0x54);
/// The STS length, in the low byte of STS_CFG.
pub const STS_LENGTH: Reg = Reg(0x02, 0x00);
pub const STS_CTRL: Reg = Reg(0x02, 0x04);
/// Starts the STS from the nonce in [`STS_IV`].
pub const STS_CTRL_LOAD_IV: u8 = 1 << 0;
pub const STS_STS: Reg = Reg(0x02, 0x08);
pub const STS_KEY: Reg = Reg(0x02, 0x0c);
pub const STS_IV: Reg = Reg(0x02, 0x1c);
pub const DGC_CFG: Reg = Reg(0x03, 0x18);
pub const DGC_CFG0: Reg = Reg(0x03, 0x1c);
pub const DGC_CFG1: Reg = Reg(0x03, 0x20);
/// The first of seven words.
pub const DGC_LUT: Reg = Reg(0x03, 0x38);
pub const DGC_DBG: Reg = Reg(0x03, 0x60);
pub const RX_CAL: Reg = Reg(0x04, 0x0c);
pub const RX_CAL_RESI: Reg = Reg(0x04, 0x14);
pub const RX_CAL_RESQ: Reg = Reg(0x04, 0x1c);
pub const RX_CAL_STS: Reg = Reg(0x04, 0x20);
/// Three bits for each GPIO pin: 0 is a normal pin, 1 its signal.
pub const GPIO_MODE: Reg = Reg(0x05, 0x00);
/// A bit for each GPIO pin, as in the next two. 1 is an input.
pub const GPIO_DIR: Reg = Reg(0x05, 0x08);
pub const GPIO_OUT: Reg = Reg(0x05, 0x0c);
pub const GPIO_RAW: Reg = Reg(0x05, 0x2c);
pub const DTUNE0: Reg = Reg(0x06, 0x00);
pub const RX_SFD_TOC: Reg = Reg(0x06, 0x02);
pub const PRE_TOC: Reg = Reg(0x06, 0x04);
pub const DTUNE3: Reg = Reg(0x06, 0x0c);
/// The top byte of DTUNE4.
pub const DTUNE4_SFD_HOLD_OFF: Reg = Reg(0x06, 0x13);
pub const RF_ENABLE: Reg = Reg(0x07, 0x00);
pub const RF_CTRL_MASK: Reg = Reg(0x07, 0x04);
pub const RF_SWITCH: Reg = Reg(0x07, 0x14);
/// Connects the transmitter to the first antenna port, all the time.
pub const RF_SWITCH_TRANSMIT: u32 = 0x01 << 24 | 1 << 16 | 1 << 12 | 1 << 8;
pub const RF_TX_CTRL_1: Reg = Reg(0x07, 0x1a);
pub const RF_TX_CTRL_2: Reg = Reg(0x07, 0x1c);
pub const TX_TEST: Reg = Reg(0x07, 0x28);
/// The first pulse generator.
pub const TX_TEST_CARRIER: u8 = 1 << 3;
pub const SAR_TEST: Reg = Reg(0x07, 0x34);
/// Turns the temperature sensor on.
pub const SAR_TEST_TEMPERATURE: u8 = 1 << 2;
pub const LDO_CTRL: Reg = Reg(0x07, 0x48);
/// The transmitter's three regulators and their references. The manual does not
/// describe these bits.
pub const LDO_CTRL_TRANSMIT: u32 = 1 << 27 | 1 << 22 | 1 << 21 | 1 << 11 | 1 << 6 | 1 << 5;
pub const LDO_RLOAD: Reg = Reg(0x07, 0x51);
/// Bit 0 starts a measurement of the temperature and the supply voltage.
pub const SAR_CTRL: Reg = Reg(0x08, 0x00);
/// Bit 0 says that it is done.
pub const SAR_STATUS: Reg = Reg(0x08, 0x04);
/// The supply voltage, then the temperature.
pub const SAR_READING: Reg = Reg(0x08, 0x08);
pub const PG_TEST: Reg = Reg(0x08, 0x18);
pub const PG_TEST_CARRIER: u16 = 0x000f;
pub const PLL_CFG: Reg = Reg(0x09, 0x00);
pub const PLL_CC: Reg = Reg(0x09, 0x04);
pub const PLL_CAL: Reg = Reg(0x09, 0x08);
/// The third byte of PLL_CAL, which is not in the manual.
pub const PLL_CAL_HIGH: Reg = Reg(0x09, 0x0a);
/// Turns on the PLL's watchdog.
pub const PLL_CAL_WATCHDOG: u8 = 1 << 3;
pub const XTAL: Reg = Reg(0x09, 0x14);
pub const AON_DIG_CFG: Reg = Reg(0x0a, 0x00);
pub const AON_CTRL: Reg = Reg(0x0a, 0x04);
pub const AON_RDATA: Reg = Reg(0x0a, 0x08);
pub const AON_ADDR: Reg = Reg(0x0a, 0x0c);
pub const AON_WDATA: Reg = Reg(0x0a, 0x10);
pub const AON_CFG: Reg = Reg(0x0a, 0x14);
/// How long to sleep, in 4096 periods of the slow clock: two bytes. This and the next
/// ones are addresses in the memory that the chip keeps while it sleeps.
pub const AON_SLEEP_TIME: u16 = 0x102;
/// Measures the slow clock. The manual says that the chip can do this, but not how. Two
/// boards slept for the right time with the result.
pub const AON_CLOCK_CTRL: u16 = 0x104;
pub const AON_CLOCK_CTRL_MEASURE: u8 = 1 << 2;
/// The period of the slow clock in periods of the 38.4 MHz crystal: two bytes.
pub const AON_CLOCK_PERIOD: u16 = 0x10e;
pub const OTP_ADDR: Reg = Reg(0x0b, 0x04);
pub const OTP_CFG: Reg = Reg(0x0b, 0x08);
pub const OTP_RDATA: Reg = Reg(0x0b, 0x10);
/// The time a frame came in, from its preamble: five bytes of time, two of
/// phase, and one of [`IP_TS_UNRELIABLE`] flags.
pub const IP_TS: Reg = Reg(0x0c, 0x00);
/// The reasons not to trust the time in [`IP_TS`].
pub const IP_TS_UNRELIABLE: u8 = 0x1f;
/// Like [`IP_TS`], from the STS. All eight flags are reasons not to trust it.
pub const STS_TS: Reg = Reg(0x0c, 0x08);
pub const CIA_DIAG_0: Reg = Reg(0x0c, 0x20);
/// The strongest sample of the preamble's impulse response: its number is in the bits
/// from 21 on.
pub const IP_DIAG_0: Reg = Reg(0x0c, 0x28);
/// The first path in the preamble's impulse response, with six fractional bits.
pub const IP_DIAG_8: Reg = Reg(0x0c, 0x48);
/// Like [`IP_DIAG_0`], from the STS.
pub const STS_DIAG_0: Reg = Reg(0x0c, 0x5c);
/// Like [`IP_DIAG_8`], from the STS.
pub const STS_DIAG_8: Reg = Reg(0x0d, 0x10);
/// The receive antenna delay, in the low half of CIA_CONF.
pub const RX_ANTD: Reg = Reg(0x0e, 0x00);
/// MINDIAG, also in CIA_CONF: keep no diagnostics of received frames.
pub const CIA_CONF_MINIMAL: u32 = 1 << 20;
/// STS_MNTH, in the third byte of STS_CONF_0.
pub const STS_MINIMUM_THRESHOLD: Reg = Reg(0x0e, 0x14);
/// RES_B0, in the first byte of STS_CONF_1.
pub const STS_TUNING: Reg = Reg(0x0e, 0x16);
/// Which checks can raise a flag in [`STS_TS`]: the top half of the last byte of
/// STS_CONF_1.
pub const STS_CHECKS: Reg = Reg(0x0e, 0x19);
/// STS_CQ_EN and FP_AGREED_EN, without STS_PGR_EN and STS_SS_EN. Those two compare
/// the STS with the preamble, and reject good frames.
pub const STS_CHECKS_ON: u8 = 1 << 5 | 1 << 4;
/// DIAG_TMC in the manual.
pub const TEST_CTRL: Reg = Reg(0x0f, 0x24);
/// TX_PSTM: send the frame again after the time in [`DX_TIME`].
pub const TEST_CTRL_REPEAT: u32 = 1 << 4;
pub const SYS_STATE: Reg = Reg(0x0f, 0x30);
pub const CLK_CTRL: Reg = Reg(0x11, 0x04);
/// The third byte of CLK_CTRL.
pub const CLK_CTRL_HIGH: Reg = Reg(0x11, 0x06);
/// Its reset value, with the clocks of the GPIO pins and of their LED outputs on.
pub const CLK_CTRL_HIGH_GPIO: u8 = 0x30 | 1 << 0 | 1 << 2 | 1 << 3 | 1 << 7;
/// BLINK_EN, and how long to blink in steps of 14 ms.
pub const LED_CTRL: Reg = Reg(0x11, 0x16);
pub const LED_CTRL_BLINK: u16 = 1 << 8 | 4;
pub const SEQ_CTRL: Reg = Reg(0x11, 0x08);
/// Bursts of listening in the first byte, the pauses between in the second.
pub const RX_SNIFF: Reg = Reg(0x11, 0x1a);
/// TXFSEQ in the manual.
pub const TX_SEQUENCE: Reg = Reg(0x11, 0x12);
/// Do not turn parts of the transmitter off between pulses.
pub const TX_SEQUENCE_OFF: u32 = 0x0d2_0874;
pub const BIAS_CTRL: Reg = Reg(0x11, 0x1f);
/// The two receive buffers. Without double buffering, the chip only uses the first.
pub const RX_BUFFERS: [Reg; 2] = [Reg(0x12, 0x00), Reg(0x13, 0x00)];
pub const RX_BUFFER: Reg = RX_BUFFERS[0];
pub const TX_BUFFER: Reg = Reg(0x14, 0x00);

/// The register file with the channel impulse responses. It is too long for the
/// offset in a header, so it needs the pointer.
pub const ACC_MEM: u8 = 0x15;
/// Reads from where [`PTR_ADDR_A`] and [`PTR_OFFSET_A`] point.
pub const INDIRECT_PTR_A: Reg = Reg(0x1d, 0x00);
pub const PTR_ADDR_A: Reg = Reg(0x1f, 0x04);
pub const PTR_OFFSET_A: Reg = Reg(0x1f, 0x08);

/// CLK_CTRL bits, in its low half.
pub mod clk_ctrl {
    /// The reset value: every clock starts by itself when the chip needs it.
    pub const AUTOMATIC: u16 = 0x0200;
    /// ACC_CLK_EN and ACC_MCLK_EN, to read the channel impulse response.
    pub const READ_CIR: u16 = AUTOMATIC | 1 << 6 | 1 << 15;
    /// Run the system and the transmitter from the PLL, all the time.
    pub const TRANSMIT: u16 = AUTOMATIC | 0b01 << 4 | 0b10;
    /// Run from the fast RC oscillator instead of the PLL.
    pub const FAST_RC: u16 = AUTOMATIC | 0b11;
}

/// SEQ_CTRL bits.
pub mod seq_ctrl {
    /// Go from IDLE_RC to IDLE_PLL.
    pub const START_PLL: u32 = 1 << 8;
    /// Go to sleep after sending a frame, unless an event is pending.
    pub const SLEEP_AFTER_TX: u32 = 1 << 11;
    /// Go to IDLE_RC.
    pub const STOP_PLL: u32 = 1 << 23;
}

/// SYS_CFG bits.
pub mod sys_cfg {
    pub const FRAME_FILTER: u32 = 1 << 0;
    pub const DISABLE_DOUBLE_BUFFER: u32 = 1 << 3;
    pub const EXTENDED_FRAMES: u32 = 1 << 4;
    pub const FAST_PHR: u32 = 1 << 5;
    pub const SPI_CHECKSUM: u32 = 1 << 6;
    pub const TIMESTAMP_FROM_PREAMBLE: u32 = 1 << 7;
    pub const TIMESTAMP_FROM_STS: u32 = 1 << 8;
    pub const RX_TIMEOUT: u32 = 1 << 9;
    /// RXAUTR: listen again after a frame that the filter rejects, or a damaged
    /// one.
    pub const KEEP_LISTENING: u32 = 1 << 10;
    /// Send the acknowledgements that frames ask for.
    pub const AUTO_ACK: u32 = 1 << 11;
    /// The STS goes between the start-of-frame delimiter and the header.
    pub const STS_BEFORE_HEADER: u32 = 1 << 12;
    /// The frame ends after the STS.
    pub const STS_ONLY: u32 = 0b11 << 12;
}

/// SYS_STATUS and SYS_ENABLE bits.
pub mod status {
    pub const PLL_LOCKED: u32 = 1 << 1;
    /// SPICRCE: the checksum of a write was wrong.
    pub const SPI_CHECKSUM_ERROR: u8 = 1 << 2;
    /// AAT: the chip is sending an acknowledgement, if it is set up to do that.
    pub const SENDING_ACK: u32 = 1 << 3;
    pub const TX_DONE: u32 = 1 << 7;
    pub const TIMESTAMP_DONE: u32 = 1 << 10;
    pub const PHR_ERROR: u32 = 1 << 12;
    /// A frame came in, good or bad. For one without data, there is nothing else.
    pub const RX_DONE: u32 = 1 << 13;
    pub const RX_GOOD: u32 = 1 << 14;
    pub const FCS_ERROR: u32 = 1 << 15;
    pub const REED_SOLOMON_ERROR: u32 = 1 << 16;
    pub const RX_TIMEOUT: u32 = 1 << 17;
    pub const PREAMBLE_TIMEOUT: u32 = 1 << 21;
    /// ARFE: the filter rejected a frame.
    pub const REJECTED: u32 = 1 << 29;
    /// CCA_FAIL, in the bits from 32 on.
    pub const CHANNEL_BUSY: u16 = 1 << 12;
    pub const SPI_READY: u32 = 1 << 23;
    pub const SFD_TIMEOUT: u32 = 1 << 26;
    pub const START_PASSED: u32 = 1 << 27;

    /// Everything that ends a reception.
    pub const RX_ENDED: u32 = RX_GOOD
        | PHR_ERROR
        | FCS_ERROR
        | REED_SOLOMON_ERROR
        | RX_TIMEOUT
        | PREAMBLE_TIMEOUT
        | SFD_TIMEOUT;

    /// Everything that ends the reception of a frame without data.
    pub const RX_STS_ENDED: u32 = RX_DONE | RX_TIMEOUT | PREAMBLE_TIMEOUT | SFD_TIMEOUT;

    /// Clears every event. The first four bytes are SYS_STATUS bits 0 to 31, the
    /// others bits 32 to 47. Reserved bits stay zero.
    pub const CLEAR_ALL: [u8; 6] = [0xfe, 0xff, 0xbf, 0x3f, 0xf2, 0x1f];
}

/// RDB_STATUS bits of the first buffer. Those of the second are the next four.
pub mod rdb_status {
    pub const RX_GOOD: u8 = 1 << 0;
    pub const TIMESTAMP_DONE: u8 = 1 << 2;
    pub const ALL: u8 = 0b1111;
}

/// AES_CFG bits. Bits 8 to 10 are the length of the tag.
pub mod aes_cfg {
    pub const DECRYPT: u16 = 1 << 0;
    pub const LOAD_KEY: u16 = 1 << 6;
    pub const CCM: u16 = 1 << 11;
}

/// AES_STS bits.
pub mod aes_status {
    pub const DONE: u8 = 1 << 0;
    pub const NOT_AUTHENTIC: u8 = 1 << 1;
    pub const ALL: u8 = 0x3f;
}

/// AON_CTRL bits.
pub mod aon_ctrl {
    pub const UPLOAD: u8 = 1 << 1;
    pub const READ: u8 = 1 << 3;
    /// Both write bits, for addresses from 0x100 on.
    pub const WRITE_HIGH: u8 = 1 << 4 | 1 << 5;
    pub const ACCESS: u8 = 1 << 7;
}

/// AON_CFG bits.
pub mod aon_cfg {
    pub const SLEEP: u8 = 1 << 0;
    pub const WAKE_ON_TIMER: u8 = 1 << 1;
    pub const WAKE_ON_SELECT: u8 = 1 << 3;
}

/// OTP_CFG bits.
pub mod otp_cfg {
    pub const MANUAL: u16 = 1 << 0;
    pub const READ: u16 = 1 << 1;
    pub const LOAD_RX_TUNING: u16 = 1 << 6;
    pub const LOAD_LDO: u16 = 1 << 7;
    pub const LOAD_BIAS: u16 = 1 << 8;
    pub const LOAD_RX_PARAMETERS: u16 = 1 << 10;
    pub const SHORT_PREAMBLE: u16 = 2 << 11;
    pub const CHANNEL_9: u16 = 1 << 13;
}

/// OTP addresses. The ones a module maker fills in are from the DWM3001C
/// datasheet, table 10.
pub mod otp {
    pub const LDO_TUNE_LOW: u16 = 0x04;
    pub const LDO_TUNE_HIGH: u16 = 0x05;
    /// What the supply voltage monitor reads at 3.0 V, in the third byte. The manual
    /// does not say which byte; with this one, two boards agreed with another ADC
    /// to 0.05 V.
    pub const VOLTAGE: u16 = 0x08;
    /// What the temperature sensor reads at 22 °C, in the low byte.
    pub const TEMPERATURE: u16 = 0x09;
    pub const BIAS_TUNE: u16 = 0x0a;
    pub const TX_POWER_CH5: u16 = 0x11;
    pub const TX_POWER_CH9: u16 = 0x13;
    pub const ANTENNA_DELAY_CH5: u16 = 0x1a;
    pub const ANTENNA_DELAY_CH9: u16 = 0x1c;
    pub const XTAL_TRIM: u16 = 0x1e;
    pub const RX_TUNE: u16 = 0x20;
    pub const PLL_LOCK_CODE: u16 = 0x35;
}
