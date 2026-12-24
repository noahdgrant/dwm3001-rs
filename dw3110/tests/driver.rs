//! Runs the driver against a simulated chip.

use std::cell::RefCell;
use std::collections::HashMap;
use std::convert::Infallible;
use std::future::{Future, pending, ready};
use std::rc::Rc;
use std::time::Duration;

use aes::Aes128;
use ccm::aead::AeadInOut;
use ccm::consts::{U4, U8, U13, U16};
use ccm::{Ccm, KeyInit};
use dw3110::{
    Address, AntennaDelay, BadFrame, Channel, Cir, CirSample, Config, DataRate, Device, Dw3110,
    Error, FrameHeader, FrameType, Instant, Pin, PinMode, PreambleLength, Start, StsLength,
    TagLength, Ticks, Timeout, TxPower,
};
use embassy_futures::block_on;
use embedded_hal::digital;
use embedded_hal::spi::{self, Operation};
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::digital::Wait;
use embedded_hal_async::spi::SpiDevice;

const SYS_CFG: (u8, u8) = (0x00, 0x10);
const SYS_TIME: (u8, u8) = (0x00, 0x1c);
const TX_FCTRL: (u8, u8) = (0x00, 0x24);
const DX_TIME: (u8, u8) = (0x00, 0x2c);
const RX_FWTO: (u8, u8) = (0x00, 0x34);
const SYS_ENABLE: (u8, u8) = (0x00, 0x3c);
const SYS_STATUS: (u8, u8) = (0x00, 0x44);
const TX_TIME: (u8, u8) = (0x00, 0x74);
const TX_ANTD: (u8, u8) = (0x01, 0x04);
const RDB_STATUS: (u8, u8) = (0x01, 0x24);
const TX_POWER: (u8, u8) = (0x01, 0x0c);
const CHAN_CTRL: (u8, u8) = (0x01, 0x14);
const STS_CFG: (u8, u8) = (0x02, 0x00);
const STS_CTRL: (u8, u8) = (0x02, 0x04);
const STS_STS: (u8, u8) = (0x02, 0x08);
const STS_KEY: (u8, u8) = (0x02, 0x0c);
const STS_IV: (u8, u8) = (0x02, 0x1c);
const DTUNE0: (u8, u8) = (0x06, 0x00);
const RX_SFD_TOC: (u8, u8) = (0x06, 0x02);
const PRE_TOC: (u8, u8) = (0x06, 0x04);
const AON_CTRL: (u8, u8) = (0x0a, 0x04);
const AON_CFG: (u8, u8) = (0x0a, 0x14);
const IP_TS: (u8, u8) = (0x0c, 0x00);
const STS_TS: (u8, u8) = (0x0c, 0x08);
const RX_ANTD: (u8, u8) = (0x0e, 0x00);
const SYS_STATE: (u8, u8) = (0x0f, 0x30);

const OFF: u8 = 0x00;
const TX: u8 = 0x01;
const RX: u8 = 0x02;
const FREE_BUFFER: u8 = 0x13;

/// What the simulated chip does when it is told to send or receive.
#[derive(Clone)]
enum Air {
    /// Nothing happens.
    Silence,
    /// These events happen.
    Events(u32),
    /// Another board is already sending.
    Busy,
    /// This payload comes in.
    Frame(Vec<u8>),
}

struct Chip {
    memory: HashMap<(u8, u8), Vec<u8>>,
    otp: HashMap<u16, u32>,
    commands: Vec<u8>,
    asleep: bool,
    /// It takes the chip a moment to fall asleep. Until then it cannot wake up.
    dozing: bool,
    /// The memory that the chip keeps while it sleeps.
    aon: Vec<u8>,
    /// The period of the clock that runs while the chip sleeps.
    slow_clock: u16,
    timer_works: bool,
    /// How often there was traffic on the SPI bus.
    transfers: usize,
    /// In which transfer to flip which bit.
    noise: Option<(usize, usize)>,
    /// What the driver sent in that transfer.
    hit: Vec<u8>,
    /// How often the PLL does not lock before it does.
    pll_failures: u8,
    calibrates: bool,
    temperature: u8,
    voltage: u8,
    air: Air,
    /// The next frame goes into the second buffer, if the chip uses both.
    second: bool,
}

impl Chip {
    fn new() -> Self {
        let mut chip = Chip {
            memory: HashMap::new(),
            otp: HashMap::from([
                (0x04, 0x1111_1111),
                (0x05, 0x0222_2222),
                (0x08, 0x0072_893b),
                (0x09, 0x0000_0075),
                (0x0a, 0x0015_0000),
                (0x11, 0x5555_5555),
                (0x13, 0x9999_9999),
                (0x1a, 0x4010_4005),
                (0x1c, 0x4020_4009),
                (0x1e, 0x0000_002a),
                (0x20, 0x1000_0240),
            ]),
            commands: Vec::new(),
            asleep: false,
            dozing: false,
            aon: vec![0x40; 0x200],
            slow_clock: 1920,
            timer_works: true,
            transfers: 0,
            noise: None,
            hit: Vec::new(),
            pll_failures: 0,
            calibrates: true,
            temperature: 0x75,
            voltage: 0x7c,
            air: Air::Silence,
            second: false,
        };
        chip.reset();
        chip
    }

    fn reset(&mut self) {
        self.memory.clear();
        self.asleep = false;
        self.set(DEV_ID, &0xdeca_0302_u32.to_le_bytes());
        self.set(SYS_ENABLE, &(1u32 << 23).to_le_bytes());
        self.set(SYS_STATUS, &(1u32 << 23).to_le_bytes());
        self.set(DTUNE0, &0x101c_u16.to_le_bytes());
    }

    fn set(&mut self, reg: (u8, u8), data: &[u8]) {
        let bytes = self
            .memory
            .entry((reg.0, 0))
            .or_insert_with(|| vec![0; 2048]);
        bytes[reg.1 as usize..][..data.len()].copy_from_slice(data);
    }

    fn get(&self, reg: (u8, u8), len: usize) -> Vec<u8> {
        if reg == (0x1d, 0x00) {
            return self.pointed_to(len);
        }
        match self.memory.get(&(reg.0, 0)) {
            Some(bytes) => bytes[reg.1 as usize..][..len].to_vec(),
            None => vec![0; len],
        }
    }

    /// Reads the channel impulse response, the only thing that needs the pointer.
    fn pointed_to(&self, len: usize) -> Vec<u8> {
        const CLK_CTRL: (u8, u8) = (0x11, 0x04);
        assert_eq!(self.get((0x1f, 0x04), 1), [0x15]);
        assert_eq!(self.u16(CLK_CTRL), 0x8240);
        let first = i32::from(self.u16((0x1f, 0x08)));
        let mut bytes = vec![0xee];
        for number in (first..).take(len / 6) {
            bytes.extend(&(1000 * number - 100_000).to_le_bytes()[..3]);
            bytes.extend(&(-number).to_le_bytes()[..3]);
        }
        assert_eq!(bytes.len(), len);
        bytes
    }

    fn u16(&self, reg: (u8, u8)) -> u16 {
        u16::from_le_bytes(self.get(reg, 2).try_into().unwrap())
    }

    fn u32(&self, reg: (u8, u8)) -> u32 {
        u32::from_le_bytes(self.get(reg, 4).try_into().unwrap())
    }

    fn raise(&mut self, events: u32) {
        let events = self.u32(SYS_STATUS) | events;
        self.set(SYS_STATUS, &events.to_le_bytes());
    }

    fn interrupt(&self) -> bool {
        let high = self.u16((0x00, 0x48)) & self.u16((0x00, 0x40)) != 0;
        !self.asleep && (high || self.u32(SYS_STATUS) & self.u32(SYS_ENABLE) != 0)
    }

    /// Handles all the bytes of a transfer, and returns what a read gives.
    fn transfer(&mut self, sent: &[u8]) -> Vec<u8> {
        self.transfers += 1;
        let mut sent = sent.to_vec();
        let noise = self.noise.filter(|(at, _)| *at == self.transfers);
        if let Some((_, bit)) = noise {
            self.hit = sent.clone();
            sent[bit / 8 % self.hit.len()] ^= 1 << (bit % 8);
        }
        let checksum = self.get(SYS_CFG, 1)[0] & 1 << 6 != 0;
        if sent[0] & 0xc0 == 0x40 {
            let mut data = self.get(register(&sent[..2]), sent.len() - 2);
            if checksum {
                sent[2..].copy_from_slice(&data);
                self.set((0x00, 0x18), &[crc8(&sent)]);
                if let Some((_, bit)) = noise.filter(|(_, bit)| *bit >= 16) {
                    data[bit / 8 - 2] ^= 1 << (bit % 8);
                }
            }
            return data;
        }
        if checksum && crc8(&sent) != 0 {
            self.raise(1 << 2);
            // What a read that became a write gives.
            return vec![0; sent.len() - 2];
        }
        sent.truncate(sent.len() - usize::from(checksum));
        match sent[..] {
            // A fast command that became a read, of nothing.
            [_] if sent[0] & 0x80 == 0 => self.set((0x00, 0x18), &[0x55]),
            [command] => {
                assert_eq!(command & 0xc1, 0x81);
                self.command(command >> 1 & 0x1f);
            }
            _ => {
                assert_eq!(sent[0] & 0xc0, 0xc0);
                self.write(register(&sent[..2]), &sent[2..]);
            }
        }
        Vec::new()
    }

    fn write(&mut self, reg: (u8, u8), data: &[u8]) {
        match reg {
            SYS_STATUS | RDB_STATUS => {
                let old = self.get(reg, data.len());
                let new: Vec<u8> = old.iter().zip(data).map(|(o, d)| o & !d).collect();
                self.set(reg, &new);
            }
            // From AES_CFG to AES_START.
            (0x01, 0x30) => {
                self.set(reg, data);
                assert_eq!(data[28], 1);
                self.run_aes();
            }
            // OTP_CFG
            (0x0b, 0x08) => {
                if data[0] & 2 != 0 {
                    let word = self.otp.get(&self.u16((0x0b, 0x04))).copied().unwrap_or(0);
                    self.set((0x0b, 0x10), &word.to_le_bytes());
                }
            }
            // SEQ_CTRL
            (0x11, 0x08) if data[1] & 1 != 0 => {
                self.set(reg, data);
                match self.pll_failures {
                    0 => self.raise(1 << 1),
                    _ => self.pll_failures -= 1,
                }
            }
            // RX_CAL
            (0x04, 0x0c) if data[0] & 0x10 != 0 && self.calibrates => self.set((0x04, 0x20), &[1]),
            // SAR_CTRL
            (0x08, 0x00) => {
                self.set((0x08, 0x04), &[data[0]]);
                // SAR_TEST turns the sensor on.
                if self.get((0x07, 0x34), 1) == [1 << 2] {
                    self.set((0x08, 0x08), &[self.voltage, self.temperature]);
                }
            }
            AON_CTRL => {
                let address = usize::from(self.u16((0x0a, 0x0c)));
                match data[0] {
                    0 | 0x80 => {}
                    0x02 => {
                        assert_eq!(self.get(AON_CFG, 1)[0] & 0x09, 0x09);
                        self.asleep = true;
                        self.dozing = true;
                    }
                    0x88 => self.set((0x0a, 0x08), &[self.aon[address]]),
                    0xb0 => {
                        self.aon[address] = self.get((0x0a, 0x10), 1)[0];
                        if (address, self.aon[address]) == (0x104, 0x44) {
                            let period = self.slow_clock.to_le_bytes();
                            self.aon[0x10e..0x110].copy_from_slice(&period);
                        }
                    }
                    other => panic!("AON_CTRL = {other:#x}"),
                }
            }
            _ => self.set(reg, data),
        }
    }

    /// Encrypts or decrypts from the transmit into the first receive buffer.
    fn run_aes(&mut self) {
        const AES_STS: (u8, u8) = (0x01, 0x50);
        let settings = self.u16((0x01, 0x30));
        // CCM*, a new key of 128 bits from AES_KEY.
        assert_eq!(settings & !0x0701, 1 << 11 | 1 << 6);
        assert_eq!(self.u32((0x01, 0x44)), 3 | 1 << 13);
        let sizes = self.u32((0x01, 0x48)) as usize;
        let (header, payload) = (sizes & 0x7f, sizes >> 7);
        assert_eq!(usize::from(self.u16((0x01, 0x40))), payload);

        let mut key: [u8; 16] = self.get((0x01, 0x54), 16).try_into().unwrap();
        key.reverse();
        let mut nonce: [u8; 13] = [0; 13];
        nonce[..11].copy_from_slice(&self.get((0x01, 0x34), 11));
        nonce[..11].reverse();
        nonce[11] = self.get((0x01, 0x43), 1)[0];
        nonce[12] = self.get((0x01, 0x42), 1)[0];

        let tag = match settings >> 8 {
            0x9 => 4,
            0xb => 8,
            0xf => 16,
            other => panic!("tag setting {other:#x}"),
        };
        let mut frame = self.get((0x14, 0), header + payload + tag);
        let (data, sent_tag) = frame.split_at_mut(header + payload);
        let (header, payload) = data.split_at_mut(header);
        let decrypt = settings & 1 != 0;
        macro_rules! run {
            ($size:ty) => {{
                let cipher = Ccm::<Aes128, $size, U13>::new(&key.into());
                let nonce = &nonce.into();
                if decrypt {
                    let tag = sent_tag.as_ref().try_into().unwrap();
                    cipher.decrypt_inout_detached(nonce, header, payload.into(), tag)
                } else {
                    cipher
                        .encrypt_inout_detached(nonce, header, payload.into())
                        .map(|tag| sent_tag.copy_from_slice(&tag))
                }
            }};
        }
        let result = match tag {
            4 => run!(U4),
            8 => run!(U8),
            _ => run!(U16),
        };
        let authentic = result.is_ok();
        self.set((0x12, 0), &frame);
        self.set(AES_STS, &[if authentic { 0x11 } else { 0x13 }]);
    }

    fn command(&mut self, command: u8) {
        self.commands.push(command);
        if command == OFF || command == FREE_BUFFER {
            return;
        }
        // SEQ_CTRL's ATX2SLP. The chip only sleeps if no event is pending.
        if self.get((0x11, 0x09), 1)[0] & 1 << 3 != 0 {
            assert_eq!(self.get(AON_CFG, 1), [0x09]);
            assert!(!self.interrupt());
            self.asleep = true;
            return;
        }
        match self.air.clone() {
            Air::Silence => {}
            Air::Events(events) => self.raise(events),
            Air::Busy => self.set((0x00, 0x48), &[0, 1 << 4]),
            Air::Frame(payload) => {
                let two_buffers = self.u32(SYS_CFG) & 1 << 3 == 0;
                let second = two_buffers && self.second;
                self.set((0x12 + u8::from(second), 0), &payload);
                if two_buffers {
                    let shift = if second { 4 } else { 0 };
                    let [ready] = self.get(RDB_STATUS, 1)[..] else {
                        unreachable!()
                    };
                    assert_eq!(ready >> shift & 0xf, 0, "both buffers are full");
                    self.set(RDB_STATUS, &[ready | 0b0111 << shift]);
                    self.second = !second;
                }
                self.set((0x00, 0x4c), &(payload.len() as u32 + 2).to_le_bytes());
                self.raise(1 << 14 | 1 << 13 | 1 << 10);
                // The chip answers with an acknowledgement, and is done at once.
                if self.u32(SYS_CFG) & 1 << 11 != 0 && payload[0] & 1 << 5 != 0 {
                    self.raise(1 << 3 | 1 << 7);
                }
            }
        }
    }
}

const DEV_ID: (u8, u8) = (0x00, 0x00);

#[derive(Clone)]
struct Shared(Rc<RefCell<Chip>>);

impl spi::ErrorType for Shared {
    type Error = Infallible;
}

impl SpiDevice for Shared {
    async fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        let mut chip = self.0.borrow_mut();
        match ops {
            [Operation::DelayNs(ns)] => {
                assert!(*ns >= 500_000);
                if chip.asleep && !chip.dozing {
                    chip.reset();
                }
                return Ok(());
            }
            _ => assert!(!chip.asleep, "SPI traffic while asleep"),
        }
        let mut sent = Vec::new();
        for op in ops.iter() {
            match op {
                Operation::Write(bytes) => sent.extend_from_slice(bytes),
                Operation::TransferInPlace(bytes) => sent.extend_from_slice(bytes),
                Operation::Read(bytes) => sent.resize(sent.len() + bytes.len(), 0),
                _ => panic!("unexpected transaction"),
            }
        }
        let answer = chip.transfer(&sent);
        match ops {
            [Operation::Write(_), Operation::Read(data)] => data.copy_from_slice(&answer),
            [Operation::TransferInPlace(bytes)] => bytes[2..].copy_from_slice(&answer),
            _ => assert_eq!(sent[0] & 0x80, 0x80),
        }
        Ok(())
    }
}

/// CRC-8 with the polynomial x⁸ + x² + x + 1.
fn crc8(bytes: &[u8]) -> u8 {
    let mut sum = 0u16;
    for byte in bytes {
        sum ^= u16::from(*byte);
        for _ in 0..8 {
            sum <<= 1;
            if sum & 0x100 != 0 {
                sum ^= 0x107;
            }
        }
    }
    sum as u8
}

/// Decodes a full address header, as in the manual's figure 3.
fn register(header: &[u8]) -> (u8, u8) {
    assert_eq!(header.len(), 2);
    assert_eq!(header[1] & 3, 0);
    let file = header[0] >> 1 & 0x1f;
    let offset = (header[0] & 1) << 6 | header[1] >> 2;
    (file, offset)
}

impl digital::ErrorType for Shared {
    type Error = Infallible;
}

impl Wait for Shared {
    async fn wait_for_high(&mut self) -> Result<(), Infallible> {
        {
            let mut chip = self.0.borrow_mut();
            if chip.asleep && chip.timer_works && chip.get(AON_CFG, 1)[0] & 2 != 0 {
                chip.reset();
            }
        }
        if !self.0.borrow().interrupt() {
            pending::<()>().await;
        }
        Ok(())
    }
    async fn wait_for_low(&mut self) -> Result<(), Infallible> {
        unimplemented!()
    }
    async fn wait_for_rising_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!()
    }
    async fn wait_for_falling_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!()
    }
    async fn wait_for_any_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!()
    }
}

/// Time is up at once, but only if nothing else happened first.
struct NoDelay(Shared);

impl DelayNs for NoDelay {
    async fn delay_ns(&mut self, ns: u32) {
        if ns >= 20_000 {
            self.0.0.borrow_mut().dozing = false;
        }
    }
}

type Radio = Dw3110<Shared, Shared, NoDelay>;

fn radio(chip: Chip) -> (Shared, Radio) {
    let chip = Shared(Rc::new(RefCell::new(chip)));
    let radio = Dw3110::new(chip.clone(), chip.clone(), NoDelay(chip.clone()));
    (chip, radio)
}

/// A radio that is ready to use.
fn ready_radio(config: Config) -> (Shared, Radio) {
    let (chip, mut radio) = radio(Chip::new());
    block_on(radio.init(config)).unwrap();
    (chip, radio)
}

impl Shared {
    fn air(&self, air: Air) {
        self.0.borrow_mut().air = air;
    }

    fn take_commands(&self) -> Vec<u8> {
        std::mem::take(&mut self.0.borrow_mut().commands)
    }
}

/// Polls a future once and drops it.
fn poll_and_drop(future: impl Future) {
    let result = block_on(embassy_futures::select::select(future, ready(())));
    assert!(matches!(
        result,
        embassy_futures::select::Either::Second(())
    ));
}

#[test]
fn init_uses_the_factory_calibration() {
    let (chip, radio) = ready_radio(Config::default());
    assert_eq!(
        radio.antenna_delay(),
        AntennaDelay::Ticks {
            tx: 0x4009,
            rx: 0x4020
        }
    );
    let chip = chip.0.borrow();
    assert_eq!(chip.u32(TX_POWER), 0x9999_9999);
    assert_eq!(chip.u16(TX_ANTD), 0x4009);
    assert_eq!(chip.u16(RX_ANTD), 0x4020);
    assert!(!chip.interrupt());

    let (chip, _) = ready_radio(Config {
        channel: Channel::Ch5,
        ..Config::default()
    });
    let chip = chip.0.borrow();
    assert_eq!(chip.u32(TX_POWER), 0x5555_5555);
    assert_eq!(chip.u16(TX_ANTD), 0x4005);
    assert_eq!(chip.u16(RX_ANTD), 0x4010);
}

#[test]
fn init_copes_with_a_blank_otp() {
    let mut chip = Chip::new();
    chip.otp.clear();
    let (chip, mut radio) = radio(chip);
    block_on(radio.init(Config::default())).unwrap();
    let chip = chip.0.borrow();
    assert_eq!(chip.u32(TX_POWER), 0x8282_8282, "its reset value");
    assert_eq!(chip.u16(TX_ANTD), 16390);
    assert_eq!(chip.u16(RX_ANTD), 16390);
}

#[test]
fn init_prefers_your_calibration() {
    let (chip, _) = ready_radio(Config {
        tx_power: TxPower::Register(0x1234_5678),
        antenna_delay: AntennaDelay::Ticks { tx: 7, rx: 8 },
        ..Config::default()
    });
    let chip = chip.0.borrow();
    assert_eq!(chip.u32(TX_POWER), 0x1234_5678);
    assert_eq!((chip.u16(TX_ANTD), chip.u16(RX_ANTD)), (7, 8));
}

#[test]
fn init_writes_the_radio_settings() {
    let (chip, _) = ready_radio(Config::default());
    {
        let chip = chip.0.borrow();
        // Code 9 both ways, 4z SFD, channel 9.
        assert_eq!(chip.u16(CHAN_CTRL), 9 << 8 | 9 << 3 | 3 << 1 | 1);
        assert_eq!(chip.u16(DTUNE0), 0x100c);
        assert_eq!(chip.u16(RX_SFD_TOC), 65);
        assert_eq!(chip.u32(SYS_CFG), 0x88);
    }
    let (chip, _) = ready_radio(Config {
        preamble_length: PreambleLength::Symbols1024,
        data_rate: DataRate::Kbps850,
        extended_frames: true,
        ..Config::default()
    });
    let chip = chip.0.borrow();
    assert_eq!(chip.u16(DTUNE0), 0x100c | 2);
    assert_eq!(chip.u16(RX_SFD_TOC), 1024 + 1 + 8 - 32);
    assert_eq!(chip.u32(SYS_CFG), 0x98);
}

#[test]
fn init_reports_what_is_wrong() {
    let mut chip = Chip::new();
    chip.set(SYS_STATUS, &[0; 4]);
    let result = block_on(radio(chip).1.init(Config::default()));
    assert_eq!(result, Err(Error::NotReady));

    let mut chip = Chip::new();
    chip.set(DEV_ID, &[0xff; 4]);
    let result = block_on(radio(chip).1.init(Config::default()));
    assert_eq!(result, Err(Error::WrongDevice(0xffff_ffff)));

    let mut chip = Chip::new();
    chip.pll_failures = u8::MAX;
    let result = block_on(radio(chip).1.init(Config::default()));
    assert_eq!(result, Err(Error::PllUnlocked));

    let mut chip = Chip::new();
    chip.calibrates = false;
    let result = block_on(radio(chip).1.init(Config::default()));
    assert_eq!(result, Err(Error::CalibrationFailed));
}

#[test]
fn init_tries_again_if_the_pll_does_not_lock() {
    const PLL_CFG: (u8, u8) = (0x09, 0x00);
    const PLL_CAL_HIGH: (u8, u8) = (0x09, 0x0a);
    for (channel, first, retry) in [
        (Channel::Ch5, 0x1f3c, 0x1f39),
        (Channel::Ch9, 0x0f3c, 0x0f39),
    ] {
        for (failures, pll_cfg, watchdog) in [(0, first, 0), (1, retry, 8), (2, retry, 8)] {
            let mut chip = Chip::new();
            chip.pll_failures = failures;
            let (chip, mut radio) = radio(chip);
            let result = block_on(radio.init(Config {
                channel,
                ..Config::default()
            }));
            assert_eq!(result, Ok(()));
            let chip = chip.0.borrow();
            assert_eq!(chip.u16(PLL_CFG), pll_cfg);
            assert_eq!(chip.get(PLL_CAL_HIGH, 1), [watchdog]);
        }
    }
}

#[test]
fn nothing_works_before_init() {
    let (_, mut radio) = radio(Chip::new());
    let result = block_on(radio.transmit(b"x", Start::Now));
    assert_eq!(result, Err(Error::NotRunning));
    assert_eq!(block_on(radio.now()), Err(Error::NotRunning));
    assert_eq!(block_on(radio.sleep()), Err(Error::NotRunning));
    assert_eq!(block_on(radio.wake()), Err(Error::NotRunning));
}

/// Whatever the settings were, the chip must end up as if it had just started with
/// the new ones.
#[test]
fn reconfigure_is_like_init() {
    let default = Config::default();
    let configs = [
        default,
        Config {
            channel: Channel::Ch5,
            preamble_length: PreambleLength::Symbols1024,
            data_rate: DataRate::Kbps850,
            extended_frames: true,
            ..default
        },
        Config {
            tx_power: TxPower::Register(0x1234_5678),
            antenna_delay: AntennaDelay::Ticks { tx: 7, rx: 8 },
            sts: Some(StsLength::Units128),
            sniff_off_micros: 16,
            ..default
        },
        Config {
            channel: Channel::Ch5,
            sts: Some(StsLength::Units64),
            address: Some(Address {
                network: 1,
                device: 2,
            }),
            ..default
        },
    ];
    // Registers that nothing uses while a setting is off, that every call sets, or that
    // only start something.
    let ignored = |config: &Config, (file, offset): (u8, usize)| match (file, offset) {
        (0x00, 0x0c..0x10 | 0x14..0x16 | 0x24..0x28) | (0x01, 0x0b) => config.address.is_none(),
        // The old key, which the driver does not use again.
        (0x02, 0x04..) => true,
        (0x02, _) | (0x0e, 0x14..0x1a) => config.sts.is_none(),
        (0x00, 0x34..0x37 | 0x3c..0x42) | (0x0b, _) | (0x11, 0x08..0x0c) => true,
        _ => false,
    };
    for old in configs {
        for new in configs {
            let (fresh, fresh_radio) = ready_radio(new);
            let (chip, mut radio) = ready_radio(old);
            chip.air(Air::Events(1 << 17));
            if old.sts.is_some() {
                block_on(radio.set_sts(&KEY, 0)).unwrap();
            }
            // Leave something behind.
            let mut buffer = [0; 8];
            let timeout = Some(Duration::from_millis(1));
            let result = block_on(radio.receive(&mut buffer, Start::Now, timeout));
            assert_eq!(result, Err(Error::Timeout));

            block_on(radio.reconfigure(new)).unwrap();
            assert_eq!(radio.antenna_delay(), fresh_radio.antenna_delay());
            for file in 0..0x20 {
                let read = |chip: &Shared| chip.0.borrow().memory.get(&(file, 0)).cloned();
                let expected = read(&fresh).unwrap_or(vec![0; 2048]);
                let actual = read(&chip).unwrap_or(vec![0; 2048]);
                for offset in (0..2048).filter(|&offset| !ignored(&new, (file, offset))) {
                    assert_eq!(
                        actual[offset], expected[offset],
                        "{file:#x}:{offset:#x}, from {old:?} to {new:?}"
                    );
                }
            }

            // The key is gone.
            let result = block_on(radio.transmit(b"x", Start::Now));
            assert_eq!(result == Err(Error::NoStsKey), new.sts.is_some());
        }
    }
}

#[test]
fn crystal_trim_stays_until_init() {
    const XTAL: (u8, u8) = (0x09, 0x14);
    let (chip, mut radio) = ready_radio(Config::default());
    assert_eq!(radio.crystal_trim(), 0x2a);
    block_on(radio.set_crystal_trim(63)).unwrap();
    block_on(radio.reconfigure(Config::default())).unwrap();
    block_on(radio.sleep()).unwrap();
    assert_eq!(block_on(radio.set_crystal_trim(1)), Err(Error::NotRunning));
    block_on(radio.wake()).unwrap();
    assert_eq!(radio.crystal_trim(), 63);
    assert_eq!(chip.0.borrow().get(XTAL, 1), [63]);

    chip.0.borrow_mut().reset();
    block_on(radio.init(Config::default())).unwrap();
    assert_eq!(radio.crystal_trim(), 0x2a);
    assert_eq!(chip.0.borrow().get(XTAL, 1), [0x2a]);
}

#[test]
#[should_panic(expected = "the crystal trim is too high")]
fn crystal_trim_has_a_limit() {
    let (_, mut radio) = ready_radio(Config::default());
    let _ = block_on(radio.set_crystal_trim(64));
}

#[test]
fn reconfigure_restarts_the_pll_only_for_another_channel() {
    const SEQ_CTRL: (u8, u8) = (0x11, 0x08);
    let (chip, mut radio) = ready_radio(Config::default());
    for (channel, restarts) in [(Channel::Ch9, false), (Channel::Ch5, true)] {
        chip.0.borrow_mut().set(SEQ_CTRL, &[0; 4]);
        block_on(radio.reconfigure(Config {
            channel,
            ..Config::default()
        }))
        .unwrap();
        assert_eq!(chip.0.borrow().u32(SEQ_CTRL) & 1 << 8 != 0, restarts);
    }

    chip.0.borrow_mut().pll_failures = u8::MAX;
    let result = block_on(radio.reconfigure(Config::default()));
    assert_eq!(result, Err(Error::PllUnlocked));
    let result = block_on(radio.reconfigure(Config::default()));
    assert_eq!(result, Err(Error::NotRunning));
}

#[test]
fn repeats_a_frame() {
    const TEST_CTRL: (u8, u8) = (0x0f, 0x24);
    for (interval, steps) in [
        (Ticks::from_micros(1000), 249_600 - 2),
        (Ticks::new(0), 2),
        (Ticks::new(u64::MAX), u32::MAX),
    ] {
        let (chip, mut radio) = ready_radio(Config::default());
        // This one is on after a reset, and has to stay on.
        chip.0.borrow_mut().set(TEST_CTRL, &[0, 0, 1 << 5, 0]);
        block_on(radio.repeat_frame(b"hello", interval)).unwrap();
        assert_eq!(chip.take_commands(), [0x01]);
        {
            let chip = chip.0.borrow();
            assert_eq!(chip.get((0x14, 0), 5), b"hello");
            assert_eq!(chip.u32(TX_FCTRL) & 0x3ff, 7);
            assert_eq!(chip.u32(DX_TIME), steps);
            assert_eq!(chip.u32(TEST_CTRL), 1 << 21 | 1 << 4);
        }

        // Only a reset ends it.
        assert_eq!(block_on(radio.now()), Err(Error::NotRunning));
        chip.0.borrow_mut().reset();
        block_on(radio.init(Config::default())).unwrap();
        assert!(block_on(radio.now()).is_ok());
    }
}

#[test]
fn transmits_a_carrier() {
    for (channel, blocks) in [(Channel::Ch5, 0x0200_3c00), (Channel::Ch9, 0x0200_1c00)] {
        let (chip, mut radio) = ready_radio(Config {
            channel,
            ..Config::default()
        });
        block_on(radio.transmit_carrier()).unwrap();
        assert_eq!(block_on(radio.now()), Err(Error::NotRunning));
        let chip = chip.0.borrow();
        assert_eq!(chip.u32((0x07, 0x00)), blocks);
        assert_eq!(chip.u32((0x07, 0x04)), blocks);
        assert_eq!(chip.get((0x07, 0x28), 1), [8]);
        assert_eq!(chip.u16((0x08, 0x18)), 0xf);
    }
}

#[test]
fn reads_the_channel_impulse_response() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    let mut samples = [CirSample::default(); 100];
    for (cir, start, first) in [
        (Cir::Preamble, 0, 0),
        (Cir::Preamble, 916, 916),
        (Cir::Sts, 412, 1024 + 412),
    ] {
        block_on(radio.read_cir(cir, start, &mut samples)).unwrap();
        for (number, sample) in (first..).zip(samples) {
            let (re, im) = (1000 * number - 100_000, -number);
            assert_eq!(sample, CirSample { re, im });
        }
        assert_eq!(chip.0.borrow().u16((0x11, 0x04)), 0x0200);
    }
    assert_eq!(CirSample { re: -3, im: 4 }.magnitude(), 5.0);
}

#[test]
#[should_panic(expected = "not that many samples")]
fn a_channel_impulse_response_has_an_end() {
    let (_, mut radio) = secure_radio(StsLength::Units64, 64);
    let mut samples = [CirSample::default(); 2];
    let _ = block_on(radio.read_cir(Cir::Sts, 511, &mut samples));
}

#[test]
fn finds_the_paths_in_the_channel_impulse_response() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    {
        // With rubbish in the other bits.
        let mut chip = chip.0.borrow_mut();
        let peak = |number: u32, rubbish: u32| (number << 21 | rubbish | 12345).to_le_bytes();
        chip.set((0x0c, 0x28), &peak(745, 1 << 31));
        chip.set(
            (0x0c, 0x48),
            &(0xffff_0000 | 740 << 6 | 16u32).to_le_bytes(),
        );
        chip.set((0x0c, 0x5c), &peak(300, 3 << 30));
        chip.set(
            (0x0d, 0x10),
            &(0xffff_8000 | 299 << 6 | 32u32).to_le_bytes(),
        );
    }
    let paths = block_on(radio.cir_paths(Cir::Preamble)).unwrap();
    assert_eq!((paths.first, paths.peak), (740.25, 745));
    let paths = block_on(radio.cir_paths(Cir::Sts)).unwrap();
    assert_eq!((paths.first, paths.peak), (299.5, 300));

    let (_, mut radio) = ready_radio(Config::default());
    let result = block_on(radio.cir_paths(Cir::Sts));
    assert_eq!(result, Err(Error::StsOff));
    let result = block_on(radio.read_cir(Cir::Sts, 0, &mut []));
    assert_eq!(result, Err(Error::StsOff));
}

#[test]
fn reads_and_writes_any_register() {
    let (chip, mut radio) = ready_radio(Config::default());
    let mut id = [0; 4];
    block_on(radio.read_register(0x00, 0x00, &mut id)).unwrap();
    assert_eq!(id, 0xdeca_0302_u32.to_le_bytes());

    let data: Vec<u8> = (1..=40).collect();
    block_on(radio.write_register(0x1f, 0x7f, &data)).unwrap();
    assert_eq!(chip.0.borrow().get((0x1f, 0x7f), 40), data);
    let mut read = [0; 40];
    block_on(radio.read_register(0x1f, 0x7f, &mut read)).unwrap();
    assert_eq!(read[..], data);

    block_on(radio.sleep()).unwrap();
    let result = block_on(radio.read_register(0x00, 0x00, &mut id));
    assert_eq!(result, Err(Error::NotRunning));
    let result = block_on(radio.write_register(0x00, 0x00, &id));
    assert_eq!(result, Err(Error::NotRunning));
}

#[test]
#[should_panic(expected = "the offset is too high")]
fn a_register_offset_has_a_limit() {
    let (_, mut radio) = ready_radio(Config::default());
    let _ = block_on(radio.read_register(0x00, 0x80, &mut [0; 4]));
}

#[test]
fn transmit_sends_the_payload_and_returns_the_time() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 7));
    chip.0.borrow_mut().set(TX_TIME, &[1, 2, 3, 4, 5]);
    let sent_at = block_on(radio.transmit(b"hello", Start::Now)).unwrap();
    assert_eq!(sent_at, Instant::from_ticks(0x05_0403_0201));
    assert_eq!(chip.take_commands(), [0x01]);

    let chip = chip.0.borrow();
    assert_eq!(chip.get((0x14, 0), 5), b"hello");
    // 7 bytes with the checksum, 6.8 Mb/s, 64 symbols.
    assert_eq!(chip.u32(TX_FCTRL), 7 | 1 << 10 | 1 << 12);
    assert!(!chip.interrupt());
}

#[test]
fn transmit_checks_the_length() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 7));
    assert!(block_on(radio.transmit(&[0; 125], Start::Now)).is_ok());
    assert!(block_on(radio.transmit(&[], Start::Now)).is_ok());
    let result = block_on(radio.transmit(&[0; 126], Start::Now));
    assert_eq!(result, Err(Error::PayloadTooLong));

    let (chip, mut radio) = ready_radio(Config {
        extended_frames: true,
        ..Config::default()
    });
    chip.air(Air::Events(1 << 7));
    assert!(block_on(radio.transmit(&[0; 1021], Start::Now)).is_ok());
    let result = block_on(radio.transmit(&[0; 1022], Start::Now));
    assert_eq!(result, Err(Error::PayloadTooLong));
}

#[test]
fn transmit_gives_up_on_a_dead_chip() {
    let (chip, mut radio) = ready_radio(Config::default());
    let result = block_on(radio.transmit(b"x", Start::Now));
    assert_eq!(result, Err(Error::NoResponse));
    // The next call cleans up first.
    chip.take_commands();
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert_eq!(chip.take_commands(), [OFF, 0x01]);
}

#[test]
fn delayed_transmit_accounts_for_the_antenna_delay() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 7));
    let wanted = Instant::from_ticks(0x12_3456_789a);
    let real = radio.send_time(wanted);
    assert!(wanted.since(real) < Ticks::new(512));
    assert_eq!(radio.send_time(real), real);

    block_on(radio.transmit(b"x", Start::At(wanted))).unwrap();
    assert_eq!(chip.take_commands(), [0x03]);
    let start = u64::from(chip.0.borrow().u32(DX_TIME)) << 8;
    assert_eq!(start % 512, 0);
    assert_eq!(Instant::from_ticks(start) + Ticks::new(0x4009), real);
}

#[test]
fn send_time_wraps_around() {
    let (_, radio) = ready_radio(Config::default());
    let wanted = Instant::from_ticks(5);
    assert!(wanted.since(radio.send_time(wanted)) < Ticks::new(512));
}

#[test]
fn a_late_start_is_an_error() {
    let (chip, mut radio) = ready_radio(Config::default());
    let start = Start::At(Instant::from_ticks(0));
    chip.air(Air::Events(1 << 27));
    let result = block_on(radio.transmit(b"x", start));
    assert_eq!(result, Err(Error::StartPassed));
    assert_eq!(chip.take_commands(), [0x03, OFF]);
    let mut buffer = [0; 8];
    let result = block_on(radio.receive(&mut buffer, start, None));
    assert_eq!(result, Err(Error::StartPassed));
    assert_eq!(chip.take_commands(), [0x04, OFF]);

    // The erratum: no warning, but the transmitter hangs.
    chip.air(Air::Silence);
    chip.0.borrow_mut().set(SYS_STATE, &[0, 0, 0x0d, 0]);
    let result = block_on(radio.transmit(b"x", start));
    assert_eq!(result, Err(Error::StartPassed));
    assert_eq!(chip.take_commands(), [0x03, OFF]);
}

#[test]
fn receive_returns_the_frame() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"hello".to_vec()));
    chip.0
        .borrow_mut()
        .set((0x0c, 0x00), &[5, 4, 3, 2, 1, 0xff, 0xff, 0xe0]);
    // -1, in 13 bits, with rubbish above them.
    chip.0.borrow_mut().set((0x0c, 0x20), &[0xff, 0xbf]);
    let mut buffer = [0; 8];
    let frame = block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
    assert_eq!(frame.payload, b"hello");
    assert_eq!(frame.received_at, Instant::from_ticks(0x01_0203_0405));
    assert_eq!(frame.clock_offset.raw(), -1);
    assert_eq!(chip.take_commands(), [0x02]);
    assert!(!chip.0.borrow().interrupt());
}

#[test]
fn receive_rejects_a_time_that_the_chip_does_not_trust() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"hello".to_vec()));
    let mut buffer = [0; 8];
    for flag in 0..5 {
        chip.0.borrow_mut().set((0x0c, 0x07), &[1 << flag]);
        let result = block_on(radio.receive(&mut buffer, Start::Now, None));
        assert_eq!(result, Err(Error::BadFrame(BadFrame::Timestamp)));
    }
    chip.0.borrow_mut().set((0x0c, 0x07), &[0]);
    assert!(block_on(radio.receive(&mut buffer, Start::Now, None)).is_ok());
}

#[test]
fn receive_checks_the_buffer() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"hello".to_vec()));
    let mut buffer = [0; 4];
    let result = block_on(radio.receive(&mut buffer, Start::Now, None));
    assert_eq!(result, Err(Error::BufferTooSmall(5)));
    assert!(block_on(radio.receive(&mut [0; 5], Start::Now, None)).is_ok());
}

#[test]
fn a_bad_frame_does_not_affect_the_next_one() {
    let (chip, mut radio) = ready_radio(Config::default());
    for (events, error) in [
        (1 << 26, Error::BadFrame(BadFrame::NoStart)),
        (1 << 12, Error::BadFrame(BadFrame::Header)),
        (1 << 16, Error::BadFrame(BadFrame::Payload)),
        (1 << 15 | 1 << 13, Error::BadFrame(BadFrame::Checksum)),
        (1 << 14 | 1 << 13, Error::BadFrame(BadFrame::Timestamp)),
        (1 << 17, Error::Timeout),
    ] {
        chip.air(Air::Events(events));
        let mut buffer = [0; 8];
        let result = block_on(radio.receive(&mut buffer, Start::Now, None));
        assert_eq!(result, Err(error));

        chip.air(Air::Frame(b"good".to_vec()));
        let mut buffer = [0; 8];
        let frame = block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        assert_eq!(frame.payload, b"good");
    }
}

#[test]
fn receive_sets_the_timeout() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 17));
    let mut receive = |timeout| {
        let mut buffer = [0; 8];
        let result = block_on(radio.receive(&mut buffer, Start::Now, timeout));
        let chip = chip.0.borrow();
        let units = chip.u32(RX_FWTO) & 0xff_ffff;
        (result.unwrap_err(), units, chip.u32(SYS_CFG) & 1 << 9 != 0)
    };
    // 1 ms is 975 units of 512 / 499.2 µs.
    let result = receive(Some(Duration::from_millis(1)));
    assert_eq!(result, (Error::Timeout, 975, true));
    let result = receive(Some(Duration::ZERO));
    assert_eq!(result, (Error::Timeout, 1, true));
    let result = receive(Some(Duration::from_millis(1075)));
    assert_eq!(result, (Error::Timeout, 1_048_125, true));
    assert_eq!(
        receive(Some(Duration::from_millis(1076))).0,
        Error::TimeoutTooLong
    );
    assert_eq!(receive(Some(Duration::MAX)).0, Error::TimeoutTooLong);
    assert!(!receive(None).2, "the timeout stays off without one");
}

#[test]
fn receive_until_stops() {
    let (chip, mut radio) = ready_radio(Config::default());
    let mut buffer = [0; 8];
    let result = block_on(radio.receive_until(&mut buffer, Start::Now, ready(())));
    assert_eq!(result, Ok(None));
    assert_eq!(chip.take_commands(), [0x02, OFF]);

    // A frame that is already there wins.
    chip.air(Air::Frame(b"hi".to_vec()));
    let mut buffer = [0; 8];
    let result = block_on(radio.receive_until(&mut buffer, Start::Now, ready(())))
        .is_ok_and(|f| f.is_some());
    assert!(result);
}

#[test]
fn listens_with_two_buffers() {
    let (chip, mut radio) = ready_radio(Config::default());
    let mut buffer = [0; 8];
    chip.air(Air::Frame(b"one".to_vec()));
    let mut listener = block_on(radio.listen()).unwrap();
    // The chip receives each frame while the driver reads the one before.
    for (now, next) in [("one", "2"), ("2", "three"), ("three", "four")] {
        chip.air(Air::Frame(next.into()));
        let frame = block_on(listener.next(&mut buffer)).unwrap();
        assert_eq!(frame.payload, now.as_bytes());
    }

    chip.air(Air::Silence);
    let result = block_on(listener.next(&mut buffer[..2]));
    assert_eq!(result, Err(Error::BufferTooSmall(4)));
    chip.take_commands();
    let result = block_on(listener.next_until(&mut buffer, ready(())));
    assert_eq!(result, Ok(None));
    assert_eq!(chip.take_commands(), [], "the receiver stays on");

    // Another call turns the receiver off, and only uses the first buffer again.
    chip.air(Air::Frame(b"last".to_vec()));
    for _ in 0..2 {
        let frame = block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        assert_eq!(frame.payload, b"last");
    }
    assert_eq!(chip.take_commands(), [OFF, RX, RX]);
}

#[test]
fn listens_on_after_a_bad_frame() {
    const REJECTED: u32 = 1 << 29;
    let mut buffer = [0; 8];
    for (config, events, error) in [
        (
            Config::default(),
            1 << 15 | 1 << 13,
            Some(BadFrame::Checksum),
        ),
        // For another board, or damaged.
        (with_address(), REJECTED, None),
        (with_address(), 1 << 15 | 1 << 13, None),
    ] {
        let (chip, mut radio) = ready_radio(config);
        chip.air(Air::Events(events));
        let mut listener = block_on(radio.listen()).unwrap();
        chip.air(Air::Frame(b"good".to_vec()));
        chip.take_commands();
        if let Some(error) = error {
            let result = block_on(listener.next(&mut buffer));
            assert_eq!(result, Err(Error::BadFrame(error)));
        }
        let frame = block_on(listener.next(&mut buffer)).unwrap();
        assert_eq!(frame.payload, b"good");
        assert_eq!(chip.take_commands(), [RX, RX, FREE_BUFFER]);
    }
}

#[test]
fn a_dropped_receive_does_not_affect_the_next_call() {
    let (chip, mut radio) = ready_radio(Config::default());
    poll_and_drop(radio.receive(&mut [0; 8], Start::Now, None));
    chip.take_commands();
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert_eq!(chip.take_commands(), [OFF, 0x01]);
}

#[test]
fn transmit_then_receive_returns_both() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"pong".to_vec()));
    chip.0.borrow_mut().set(TX_TIME, &[9, 0, 0, 0, 0]);
    let mut buffer = [0; 8];
    let timeout = Some(Duration::from_millis(1));
    let (sent_at, frame) =
        block_on(radio.transmit_then_receive(b"ping", Start::Now, &mut buffer, timeout)).unwrap();
    assert_eq!(sent_at, Instant::from_ticks(9));
    assert_eq!(frame.payload, b"pong");
    assert_eq!(chip.take_commands(), [0x0c]);
    let at = Start::At(Instant::from_ticks(0));
    block_on(radio.transmit_then_receive(b"ping", at, &mut buffer, timeout)).unwrap();
    assert_eq!(chip.take_commands(), [0x0d]);
}

#[test]
fn sleep_and_wake() {
    let (chip, mut radio) = ready_radio(Config::default());
    block_on(radio.wake()).unwrap();
    block_on(radio.sleep()).unwrap();
    assert!(chip.0.borrow().asleep);
    // This must not touch the bus: that could wake the chip.
    let result = block_on(radio.transmit(b"x", Start::Now));
    assert_eq!(result, Err(Error::NotRunning));

    block_on(radio.wake()).unwrap();
    assert_eq!(chip.0.borrow().u16(TX_ANTD), 0x4009, "set up again");
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
}

#[test]
fn sleeps_for_a_set_time() {
    let (chip, mut radio) = ready_radio(Config::default());
    // 20 kHz, as in the manual's example.
    for (time, steps) in [
        (Duration::from_millis(4920), 24),
        (Duration::ZERO, 1),
        (Duration::from_millis(300), 1),
        (Duration::from_millis(310), 2),
        (Duration::from_secs(13_421), 65_532),
    ] {
        block_on(radio.sleep_for(time)).unwrap();
        let chip = chip.0.borrow();
        let set = u16::from_le_bytes([chip.aon[0x102], chip.aon[0x103]]);
        assert_eq!(set, steps, "{time:?}");
        assert_eq!(chip.aon[0x104], 0x40, "as it was");
        assert_eq!(chip.u16(TX_ANTD), 0x4009, "set up again");
    }
    let result = block_on(radio.sleep_for(Duration::from_secs(13_500)));
    assert_eq!(result, Err(Error::TimeoutTooLong));
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();

    chip.0.borrow_mut().slow_clock = 0;
    let result = block_on(radio.sleep_for(Duration::from_secs(1)));
    assert_eq!(result, Err(Error::NoResponse));
}

#[test]
fn wakes_a_chip_whose_timer_did_not() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.0.borrow_mut().timer_works = false;
    let result = block_on(radio.sleep_for(Duration::from_secs(1)));
    assert_eq!(result, Err(Error::NoResponse));
    assert!(chip.0.borrow().asleep);
    block_on(radio.wake()).unwrap();

    // The same as if the call was dropped, and the chip then woke up by itself.
    let _ = block_on(radio.sleep_for(Duration::from_secs(1)));
    chip.0.borrow_mut().reset();
    block_on(radio.wake()).unwrap();
    assert_eq!(chip.0.borrow().u16(TX_ANTD), 0x4009, "set up again");
}

#[test]
fn sleeps_after_a_frame() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.take_commands();
    block_on(radio.transmit_then_sleep(b"x")).unwrap();
    assert_eq!(chip.take_commands(), [TX]);
    assert!(chip.0.borrow().asleep);
    assert_eq!(chip.0.borrow().get((0x14, 0), 1), b"x");
    assert_eq!(block_on(radio.now()), Err(Error::NotRunning));

    block_on(radio.wake()).unwrap();
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert!(!chip.0.borrow().asleep);
}

#[test]
fn pins_keep_out_of_each_others_way() {
    let (chip, mut radio) = ready_radio(Config::default());
    let registers = || {
        let chip = chip.0.borrow();
        assert_eq!(chip.get((0x11, 0x06), 1), [0xbd], "their clock runs");
        let mode = chip.u32((0x05, 0x00));
        (mode, chip.u16((0x05, 0x08)), chip.u16((0x05, 0x0c)))
    };
    chip.0.borrow_mut().set((0x05, 0x08), &[0xff, 0x01]);

    block_on(radio.set_pin(Pin::Gpio0, PinMode::High)).unwrap();
    assert_eq!(registers(), (0, 0x1fe, 1));
    block_on(radio.set_pin(Pin::Gpio6, PinMode::High)).unwrap();
    assert_eq!(registers(), (0, 0x1be, 0x41));
    block_on(radio.set_pin(Pin::Gpio0, PinMode::Low)).unwrap();
    assert_eq!(registers(), (0, 0x1be, 0x40));
    block_on(radio.set_pin(Pin::Gpio3, PinMode::Signal)).unwrap();
    assert_eq!(registers(), (1 << 9, 0x1b6, 0x40));
    assert_eq!(chip.0.borrow().u16((0x11, 0x16)), 0x104, "blinks");
    block_on(radio.set_pin(Pin::Gpio6, PinMode::Signal)).unwrap();
    assert_eq!(registers(), (1 << 18 | 1 << 9, 0x1b6, 0x40));
    block_on(radio.set_pin(Pin::Gpio3, PinMode::Input)).unwrap();
    assert_eq!(registers(), (1 << 18, 0x1be, 0x40));

    chip.0.borrow_mut().set((0x05, 0x2c), &[1 << 5, 0]);
    assert_eq!(block_on(radio.pin_is_high(Pin::Gpio5)), Ok(true));
    assert_eq!(block_on(radio.pin_is_high(Pin::Gpio4)), Ok(false));
}

#[test]
fn the_checksum_covers_everything() {
    let (chip, radio) = radio(Chip::new());
    let mut radio = radio.with_spi_checksum();
    block_on(radio.init(Config::default())).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0xc8);

    let mut buffer = [0; 127];
    chip.air(Air::Frame(vec![7; 100]));
    let frame = block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
    assert_eq!(frame.payload, [7; 100]);
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(&[9; 125], Start::Now)).unwrap();
    assert_eq!(chip.0.borrow().get((0x14, 0), 125), [9; 125]);
    block_on(radio.transmit_sts(Start::Now)).unwrap_err();
    block_on(radio.reconfigure(Config::default())).unwrap();
    block_on(radio.sleep()).unwrap();
    block_on(radio.wake()).unwrap();
    block_on(radio.transmit_then_sleep(b"x")).unwrap();
    block_on(radio.wake()).unwrap();
    block_on(radio.sleep_for(Duration::from_secs(1))).unwrap();
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
}

#[test]
fn the_checksum_finds_wrong_bits() {
    // The payload is long enough for the driver's other way to write.
    let work = |radio: &mut Radio| block_on(radio.transmit(&[9; 20], Start::Now));
    let start = || {
        let (chip, radio) = radio(Chip::new());
        let mut radio = radio.with_spi_checksum();
        block_on(radio.init(Config::default())).unwrap();
        chip.air(Air::Events(1 << 7));
        (chip, radio)
    };
    let (chip, mut radio) = start();
    let before = chip.0.borrow().transfers;
    work(&mut radio).unwrap();
    let after = chip.0.borrow().transfers;

    for transfer in before + 1..=after {
        // The bit that makes the difference between a read and a write, and one of the
        // data. A command only has the first byte and its checksum.
        for bit in [7, 17] {
            let (chip, mut radio) = start();
            chip.0.borrow_mut().noise = Some((transfer, bit));
            match work(&mut radio) {
                Err(error) => {
                    assert_eq!(error, Error::SpiChecksum);
                    assert_eq!(block_on(radio.now()), Err(Error::NotRunning));
                }
                // This is the driver's own check for errors. It does not matter if that
                // goes wrong after a good write.
                Ok(_) => assert_eq!(chip.0.borrow().hit, [0x41, 0x10, 0], "bit {bit}"),
            }
        }
    }
}

#[test]
fn sends_only_if_the_channel_is_clear() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.take_commands();
    let listen = Duration::from_micros(100);

    chip.air(Air::Events(1 << 7));
    chip.0.borrow_mut().set(TX_TIME, &[5, 0, 0, 0, 0]);
    let sent_at = block_on(radio.transmit_if_clear(b"hello", listen)).unwrap();
    assert_eq!(sent_at, Instant::from_ticks(5));
    assert_eq!(chip.take_commands(), [0x0b]);
    // In chunks of eight symbols of 1.018 µs.
    assert_eq!(chip.0.borrow().u16(PRE_TOC), 13);

    chip.air(Air::Busy);
    let result = block_on(radio.transmit_if_clear(b"hello", listen));
    assert_eq!(result, Err(Error::ChannelBusy));
    assert!(!chip.0.borrow().interrupt());

    // A normal receive call must not keep the timeout.
    chip.air(Air::Frame(vec![1]));
    block_on(radio.receive(&mut [0; 4], Start::Now, None)).unwrap();
    assert_eq!(chip.0.borrow().u16(PRE_TOC), 0);

    let result = block_on(radio.transmit_if_clear(b"hello", Duration::from_secs(1)));
    assert_eq!(result, Err(Error::TimeoutTooLong));
}

#[test]
fn the_filter_settings_stay_until_init() {
    const EUI_64: (u8, u8) = (0x00, 0x04);
    const FF_CFG: (u8, u8) = (0x00, 0x14);
    let config = Config {
        address: Some(Address {
            network: 0x1234,
            device: 1,
        }),
        ..Config::default()
    };
    let mut chip = Chip::new();
    chip.set(EUI_64, &[8, 7, 6, 5, 4, 3, 2, 1]);
    let (chip, mut radio) = radio(chip);
    block_on(radio.init(config)).unwrap();
    assert_eq!(radio.long_address(), 0x0102_0304_0506_0708);
    assert_eq!(chip.0.borrow().u16(FF_CFG), 1 << 1);

    block_on(radio.set_long_address(0xff)).unwrap();
    block_on(radio.set_frame_types(&[FrameType::Beacon, FrameType::Command])).unwrap();
    let check = || {
        let chip = chip.0.borrow();
        assert_eq!(chip.get(EUI_64, 8), [0xff, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(chip.u16(FF_CFG), 1 << 0 | 1 << 3);
    };
    check();
    block_on(radio.sleep()).unwrap();
    block_on(radio.wake()).unwrap();
    check();
    block_on(radio.reconfigure(config)).unwrap();
    check();

    chip.0.borrow_mut().reset();
    block_on(radio.init(config)).unwrap();
    assert_eq!(radio.long_address(), 0);
    assert_eq!(chip.0.borrow().u16(FF_CFG), 1 << 1);
}

fn with_address() -> Config {
    Config {
        address: Some(Address {
            network: 0x1234,
            device: 1,
        }),
        ..Config::default()
    }
}

#[test]
fn waits_until_the_acknowledgement_is_out() {
    let (chip, mut radio) = ready_radio(with_address());
    let mut header = FrameHeader::data(0x1234, Device::Short(1), Device::Short(2));
    header.request_ack = true;
    let mut frame = [0; 9];
    header.write_to(&mut frame);
    chip.air(Air::Frame(frame.to_vec()));
    let mut buffer = [0; 20];

    block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
    assert_ne!(chip.0.borrow().u32(SYS_ENABLE), 1 << 7, "off at first");

    block_on(radio.set_auto_ack(true)).unwrap();
    for buffer in [&mut buffer[..], &mut []] {
        let result = block_on(radio.receive(buffer, Start::Now, None));
        assert!(matches!(result, Ok(_) | Err(Error::BufferTooSmall(9))));
        assert_eq!(chip.0.borrow().u32(SYS_ENABLE), 1 << 7);
    }

    // The preamble of an acknowledgement is as long as set here.
    block_on(radio.sleep()).unwrap();
    block_on(radio.wake()).unwrap();
    let chip = chip.0.borrow();
    assert_ne!(chip.u32(SYS_CFG) & 1 << 11, 0);
    assert_ne!(chip.u32(TX_FCTRL), 0);
}

#[test]
fn transmit_with_ack_checks_the_answer() {
    const FF_CFG: (u8, u8) = (0x00, 0x14);
    let (chip, mut radio) = ready_radio(with_address());
    let mut header = FrameHeader::data(0x1234, Device::Short(2), Device::Short(1));
    header.request_ack = true;
    header.sequence = 7;
    let mut frame = [0; 9];
    header.write_to(&mut frame);

    chip.0.borrow_mut().set(TX_TIME, &[5, 0, 0, 0, 0]);
    chip.take_commands();
    for (answer, expected) in [
        (vec![0x02, 0, 7], Ok(Instant::from_ticks(5))),
        // More data follows.
        (vec![0x12, 0, 7], Ok(Instant::from_ticks(5))),
        (vec![0x02, 0, 8], Err(Error::NoAck)),
        (vec![0x01, 0, 7], Err(Error::NoAck)),
        (vec![0x02, 0, 7, 0], Err(Error::NoAck)),
    ] {
        chip.air(Air::Frame(answer));
        assert_eq!(block_on(radio.transmit_with_ack(&frame)), expected);
        assert_eq!(chip.0.borrow().u16(FF_CFG), 1 << 2);
    }
    assert_eq!(chip.take_commands()[0], 0x0c);
    chip.air(Air::Events(1 << 17));
    let result = block_on(radio.transmit_with_ack(&frame));
    assert_eq!(result, Err(Error::NoAck));

    // The next call must let data frames through again.
    chip.air(Air::Frame(frame.to_vec()));
    block_on(radio.receive(&mut [0; 9], Start::Now, None)).unwrap();
    assert_eq!(chip.0.borrow().u16(FF_CFG), 1 << 1);
}

#[test]
fn encrypts_and_decrypts() {
    let (chip, mut radio) = ready_radio(Config::default());
    // RFC 3610, packet vector 1.
    let key: [u8; 16] = std::array::from_fn(|i| 0xc0 + i as u8);
    let nonce = [0, 0, 0, 3, 2, 1, 0, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5];
    let plain: [u8; 31] = std::array::from_fn(|i| i as u8);
    let mut frame = [0; 39];
    frame[..31].copy_from_slice(&plain);
    let tag = TagLength::Bytes8;
    block_on(radio.encrypt(&key, &nonce, 8, &mut frame, tag)).unwrap();
    assert_eq!(frame[..8], plain[..8]);
    #[rustfmt::skip]
    assert_eq!(
        frame[8..],
        [
            0x58, 0x8c, 0x97, 0x9a, 0x61, 0xc6, 0x63, 0xd2, 0xf0, 0x66, 0xd0, 0xc2, 0xc0, 0xf9,
            0x89, 0x80, 0x6d, 0x5f, 0x6b, 0x61, 0xda, 0xc3, 0x84, 0x17, 0xe8, 0xd1, 0x2c, 0xfd,
            0xf9, 0x26, 0xe0,
        ]
    );

    let mut forged = frame;
    forged[3] ^= 1;
    let before = forged;
    let result = block_on(radio.decrypt(&key, &nonce, 8, &mut forged, tag));
    assert_eq!(result, Err(Error::NotAuthentic));
    assert_eq!(forged, before);
    let payload = block_on(radio.decrypt(&key, &nonce, 8, &mut frame, tag)).unwrap();
    assert_eq!(payload, &plain[8..]);

    for tag in [TagLength::Bytes4, TagLength::Bytes16] {
        for (header, payload) in [(0, 1), (1, 0), (9, 80)] {
            let mut frame = vec![7; header + payload + tag.bytes()];
            block_on(radio.encrypt(&key, &nonce, header, &mut frame, tag)).unwrap();
            let result = block_on(radio.decrypt(&key, &nonce, header, &mut frame, tag));
            assert_eq!(result.unwrap(), vec![7; payload]);
        }
    }
    assert_eq!(chip.take_commands(), []);
}

#[test]
fn frames_of_the_wrong_length_are_not_authentic() {
    let (chip, mut radio) = ready_radio(Config::default());
    let transfers = chip.0.borrow().transfers;
    // The last one is only a tag: the chip would accept any.
    for (header, length) in [(9, 0), (9, 7), (9, 16), (128, 125), (0, 8)] {
        let mut frame = vec![0; length];
        let result =
            block_on(radio.decrypt(&[0; 16], &[0; 13], header, &mut frame, TagLength::Bytes8));
        assert_eq!(result, Err(Error::NotAuthentic), "{header} {length}");
    }
    let mut long = [0; 126];
    let result = block_on(radio.encrypt(&[0; 16], &[0; 13], 9, &mut long, TagLength::Bytes8));
    assert_eq!(result, Err(Error::PayloadTooLong));
    assert_eq!(chip.0.borrow().transfers, transfers);
}

#[test]
#[should_panic(expected = "too short")]
fn encrypt_needs_something_to_protect() {
    let (_, mut radio) = ready_radio(Config::default());
    let tag = TagLength::Bytes8;
    let _ = block_on(radio.encrypt(&[0; 16], &[0; 13], 0, &mut [0; 8], tag));
}

#[test]
fn now_reads_the_top_of_the_clock() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.0.borrow_mut().set(SYS_TIME, &[2, 0, 0, 1]);
    let now = block_on(radio.now()).unwrap();
    assert_eq!(now, Instant::from_ticks(0x01_0000_0200));
}

const KEY: [u8; 16] = *b"0123456789abcdef";

/// A radio with an STS, a key, and a frame in the air. Its preamble says that it
/// came in at 1, and its STS says 2.
fn secure_radio(length: StsLength, quality: i16) -> (Shared, Radio) {
    let (chip, mut radio) = ready_radio(Config {
        sts: Some(length),
        ..Config::default()
    });
    block_on(radio.set_sts(&KEY, 0)).unwrap();
    chip.air(Air::Frame(b"hello".to_vec()));
    {
        let mut chip = chip.0.borrow_mut();
        chip.set(IP_TS, &[1, 0, 0, 0, 0, 0, 0, 0]);
        chip.set(STS_TS, &[2, 0, 0, 0, 0, 0xff, 0xff, 0]);
        // Twelve bits, with rubbish above them.
        chip.set(STS_STS, &(quality as u16 ^ 0x5000).to_le_bytes());
    }
    (chip, radio)
}

fn receive(radio: &mut Radio) -> Result<Instant, Error<Infallible, Infallible>> {
    let mut buffer = [0; 8];
    block_on(radio.receive(&mut buffer, Start::Now, None)).map(|frame| frame.received_at)
}

#[test]
fn sts_settings() {
    for (length, code, threshold) in [
        (StsLength::Units32, 3, 8),
        (StsLength::Units64, 7, 12),
        (StsLength::Units1024, 127, 48),
    ] {
        let (chip, _) = secure_radio(length, 0);
        let chip = chip.0.borrow();
        assert_eq!(chip.u32(SYS_CFG), 0x1188);
        assert_eq!(chip.get(STS_CFG, 1), [code]);
        assert_eq!(chip.get((0x0e, 0x14), 1), [threshold]);
        assert_eq!(chip.get((0x0e, 0x16), 1), [0x9b]);
        // Without the two checks that compare the STS with the preamble.
        assert_eq!(chip.get((0x0e, 0x19), 1), [0x30]);
    }
}

#[test]
fn sts_stays_on_with_a_receive_timeout() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    let timeout = Some(Duration::from_millis(1));
    block_on(radio.receive(&mut [0; 8], Start::Now, timeout)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x1188 | 1 << 9);
}

#[test]
fn transmits_without_data() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    chip.air(Air::Events(1 << 7));
    chip.0.borrow_mut().set(TX_TIME, &[1, 2, 3, 4, 5]);
    let sent_at = block_on(radio.transmit_sts(Start::Now));
    assert_eq!(sent_at, Ok(Instant::from_ticks(0x05_0403_0201)));
    assert_eq!(chip.take_commands(), [0x01]);
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x3188);

    // Only for that call.
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x1188);
}

#[test]
fn receives_without_data() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    chip.air(Air::Events(1 << 13 | 1 << 10));
    let mut receive = |timeout| block_on(radio.receive_sts(Start::Now, timeout));
    let frame = receive(None).unwrap();
    assert_eq!(frame.received_at, Instant::from_ticks(2));
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x3188);
    assert!(!chip.0.borrow().interrupt());
    receive(Some(Duration::from_millis(1))).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x3188 | 1 << 9);

    for (events, error) in [
        (1 << 13, Error::BadFrame(BadFrame::Timestamp)),
        (1 << 26, Error::BadFrame(BadFrame::NoStart)),
        (1 << 17, Error::Timeout),
        (1 << 21, Error::Timeout),
    ] {
        chip.air(Air::Events(events));
        assert_eq!(receive(None), Err(error));
        assert!(!chip.0.borrow().interrupt());
    }

    // Only for that call.
    chip.air(Air::Frame(b"hello".to_vec()));
    block_on(radio.receive(&mut [0; 8], Start::Now, None)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x1188);
}

#[test]
fn a_frame_without_data_needs_the_right_sts() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 38);
    chip.air(Air::Events(1 << 13 | 1 << 10));
    let result = block_on(radio.receive_sts(Start::Now, None));
    assert_eq!(result, Err(Error::BadFrame(BadFrame::Sts)));

    let (_, mut radio) = ready_radio(Config::default());
    let result = block_on(radio.transmit_sts(Start::Now));
    assert_eq!(result, Err(Error::StsOff));
    let result = block_on(radio.receive_sts(Start::Now, None));
    assert_eq!(result, Err(Error::StsOff));
}

#[test]
fn a_frame_without_data_has_no_address() {
    let config = Config {
        sts: Some(StsLength::Units64),
        address: Some(Address {
            network: 1,
            device: 2,
        }),
        ..Config::default()
    };
    let (chip, mut radio) = ready_radio(config);
    block_on(radio.set_sts(&KEY, 0)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x1589);
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit_sts(Start::Now)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x3188);
}

#[test]
fn data_can_go_without_the_sts() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    let sys_cfg = || chip.0.borrow().u32(SYS_CFG);
    block_on(radio.set_data_sts(false)).unwrap();
    assert_eq!(sys_cfg(), 0x88);

    // The preamble gives the time, and a bad STS does not matter.
    chip.0.borrow_mut().set(STS_STS, &[0, 0]);
    assert_eq!(receive(&mut radio), Ok(Instant::from_ticks(1)));
    assert_eq!(sys_cfg(), 0x88);
    let sts = block_on(radio.cir_paths(Cir::Sts));
    assert_eq!(sts, Err(Error::StsOff));

    // Frames without data still have one, and use the same key.
    chip.air(Air::Events(1 << 13 | 1 << 10));
    let frame = block_on(radio.receive_sts(Start::Now, None));
    assert_eq!(frame, Err(Error::BadFrame(BadFrame::Sts)));
    assert_eq!(sys_cfg(), 0x3188);
    chip.0.borrow_mut().set(STS_STS, &[64, 0]);
    let frame = block_on(radio.receive_sts(Start::Now, None)).unwrap();
    assert_eq!(frame.received_at, Instant::from_ticks(2));
    block_on(radio.cir_paths(Cir::Sts)).unwrap();

    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert_eq!(sys_cfg(), 0x88);
    block_on(radio.transmit_sts(Start::Now)).unwrap();
    assert_eq!(sys_cfg(), 0x3188);

    // Back to an STS in all frames.
    block_on(radio.set_data_sts(true)).unwrap();
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    assert_eq!(sys_cfg(), 0x1188);
}

#[test]
fn data_without_the_sts_needs_no_key() {
    let config = Config {
        sts: Some(StsLength::Units64),
        ..Config::default()
    };
    let (chip, mut radio) = ready_radio(config);
    chip.air(Air::Events(1 << 7));
    block_on(radio.set_data_sts(false)).unwrap();
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    let result = block_on(radio.transmit_sts(Start::Now));
    assert_eq!(result, Err(Error::NoStsKey));

    // It stays until `init`.
    block_on(radio.reconfigure(config)).unwrap();
    assert_eq!(chip.0.borrow().u32(SYS_CFG), 0x88);
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    chip.0.borrow_mut().reset();
    block_on(radio.init(config)).unwrap();
    let result = block_on(radio.transmit(b"x", Start::Now));
    assert_eq!(result, Err(Error::NoStsKey));
}

#[test]
fn sts_key_and_nonce_go_in_last_byte_first() {
    let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
    chip.0.borrow_mut().set(STS_CTRL, &[0]);
    let nonce = 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100;
    block_on(radio.set_sts(&KEY, nonce)).unwrap();
    let chip = chip.0.borrow();
    assert_eq!(chip.get(STS_KEY, 16), b"fedcba9876543210");
    assert_eq!(chip.get(STS_IV, 16), (0..16).collect::<Vec<u8>>());
    assert_eq!(chip.get(STS_CTRL, 1), [1]);
}

#[test]
fn sts_gives_the_receive_time() {
    let (_, mut radio) = secure_radio(StsLength::Units64, 64);
    assert_eq!(receive(&mut radio), Ok(Instant::from_ticks(2)));
}

#[test]
fn sts_needs_enough_quality() {
    let wrong = Err(Error::BadFrame(BadFrame::Sts));
    for (length, enough) in [
        (StsLength::Units32, 20),
        (StsLength::Units64, 39),
        (StsLength::Units128, 77),
        (StsLength::Units1024, 615),
    ] {
        let (_, mut radio) = secure_radio(length, enough);
        assert!(receive(&mut radio).is_ok());
        let (_, mut radio) = secure_radio(length, enough - 1);
        assert_eq!(receive(&mut radio), wrong);
    }
    // Negative, which looks like a lot without the sign.
    let (_, mut radio) = secure_radio(StsLength::Units64, -1);
    assert_eq!(receive(&mut radio), wrong);
}

#[test]
fn sts_time_with_any_warning_is_an_error() {
    for flag in 0..8 {
        let (chip, mut radio) = secure_radio(StsLength::Units64, 64);
        chip.0.borrow_mut().set((0x0c, 0x0f), &[1 << flag]);
        let result = receive(&mut radio);
        assert_eq!(result, Err(Error::BadFrame(BadFrame::Sts)));
    }
}

#[test]
fn sts_needs_a_key() {
    let (chip, mut radio) = ready_radio(Config {
        sts: Some(StsLength::Units64),
        ..Config::default()
    });
    let check = |radio: &mut Radio| {
        let result = block_on(radio.transmit(b"x", Start::Now));
        assert_eq!(result, Err(Error::NoStsKey));
        assert_eq!(receive(radio), Err(Error::NoStsKey));
        let result =
            block_on(radio.transmit_then_receive(b"x", Start::Now, &mut [0; 8], None)).map(|_| ());
        assert_eq!(result, Err(Error::NoStsKey));
        assert_eq!(chip.take_commands(), []);
    };
    check(&mut radio);

    block_on(radio.set_sts(&KEY, 0)).unwrap();
    chip.air(Air::Events(1 << 7));
    block_on(radio.transmit(b"x", Start::Now)).unwrap();
    chip.take_commands();

    // The chip forgets the key when it sleeps.
    block_on(radio.sleep()).unwrap();
    assert_eq!(block_on(radio.set_sts(&KEY, 0)), Err(Error::NotRunning));
    block_on(radio.wake()).unwrap();
    check(&mut radio);
}

#[test]
fn a_key_without_sts_is_an_error() {
    let (_, mut radio) = ready_radio(Config::default());
    assert_eq!(block_on(radio.set_sts(&KEY, 0)), Err(Error::StsOff));
}

#[test]
fn receive_returns_the_signal_strength() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"hello".to_vec()));
    {
        // Values from a real board, with rubbish in the reserved bits.
        let mut chip = chip.0.borrow_mut();
        chip.set((0x0c, 0x2c), &(0xfffe_0000 | 10u32).to_le_bytes());
        chip.set((0x0c, 0x30), &(0xffc0_0000 | 4775u32).to_le_bytes());
        chip.set((0x0c, 0x34), &2841u32.to_le_bytes());
        chip.set((0x0c, 0x38), &2320u32.to_le_bytes());
        chip.set((0x0c, 0x58), &(0xffff_f000 | 42u32).to_le_bytes());
    }
    let mut receive = |gain: u32| {
        let decision = 0x8fff_ffff | gain << 28;
        chip.0
            .borrow_mut()
            .set((0x03, 0x60), &decision.to_le_bytes());
        let mut buffer = [0; 8];
        let frame = block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        (frame.signal.power_dbm(), frame.signal.first_path_dbm())
    };
    let (power, first_path) = receive(0);
    assert!((power - -80.95).abs() < 0.01, "{power}");
    assert!((first_path - -90.61).abs() < 0.01, "{first_path}");
    let (power, first_path) = receive(3);
    assert!((power - -62.95).abs() < 0.01, "{power}");
    assert!((first_path - -72.61).abs() < 0.01, "{first_path}");
}

#[test]
fn init_keeps_the_receive_antenna_delay_and_turns_diagnostics_on() {
    let mut chip = Chip::new();
    chip.set(RX_ANTD, &0x0011_4015u32.to_le_bytes());
    let (chip, mut radio) = radio(chip);
    block_on(radio.init(Config::default())).unwrap();
    assert_eq!(chip.0.borrow().u32(RX_ANTD), 0x0001_4020);
}

#[test]
fn wake_remembers_the_factory_calibration() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.0.borrow_mut().otp.clear();
    block_on(radio.sleep()).unwrap();
    block_on(radio.wake()).unwrap();
    let chip = chip.0.borrow();
    assert_eq!(chip.u32(TX_POWER), 0x9999_9999);
    assert_eq!(chip.u16(TX_ANTD), 0x4009);
    assert_eq!(chip.u16(RX_ANTD), 0x4020);
    assert_eq!(chip.get((0x09, 0x14), 1), [0x2a], "crystal trim");
    assert_eq!(chip.get((0x11, 0x1f), 1), [0x15], "bias");
}

#[test]
fn sniff_mode_is_only_for_receiving() {
    const RX_SNIFF: (u8, u8) = (0x11, 0x1a);
    let (chip, mut radio) = ready_radio(Config {
        sniff_off_micros: 100,
        ..Config::default()
    });
    let sniff = || chip.0.borrow().get(RX_SNIFF, 2);
    let mut buffer = [0; 8];
    chip.air(Air::Frame(b"hello".to_vec()));
    for _ in 0..2 {
        assert_eq!(sniff(), [0, 0]);
        block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        assert_eq!(sniff(), [3, 100]);
        block_on(radio.transmit_then_receive(b"x", Start::Now, &mut buffer, None)).unwrap();
        assert_eq!(sniff(), [0, 0]);
        block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        chip.air(Air::Events(1 << 7));
        block_on(radio.transmit(b"x", Start::Now)).unwrap();
        assert_eq!(sniff(), [0, 0]);

        chip.air(Air::Frame(b"hello".to_vec()));
        block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        // The chip forgets it when it sleeps.
        block_on(radio.sleep()).unwrap();
        block_on(radio.wake()).unwrap();
    }

    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Frame(b"hello".to_vec()));
    block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
    assert_eq!(chip.0.borrow().get(RX_SNIFF, 2), [0, 0]);
}

#[test]
fn an_address_turns_the_filter_on() {
    const PANADR: (u8, u8) = (0x00, 0x0c);
    const FF_CFG: (u8, u8) = (0x00, 0x14);
    let address = Some(Address {
        network: 0x1234,
        device: 0x0002,
    });
    let config = Config {
        address,
        ..Config::default()
    };
    let filters = |chip: &Shared| chip.0.borrow().u32(SYS_CFG) & (1 << 0 | 1 << 10);
    let (chip, mut radio) = ready_radio(config);
    assert_eq!(chip.0.borrow().u32(PANADR), 0x1234_0002);
    assert_eq!(chip.0.borrow().u16(FF_CFG), 1 << 1);
    assert_eq!(filters(&chip), 1 << 0 | 1 << 10);

    // It stays on with a timeout, and neither an ignored frame nor a damaged one
    // ends the call.
    chip.air(Air::Events(1 << 29 | 1 << 12 | 1 << 15 | 1 << 16 | 1 << 26));
    let timeout = Some(Duration::from_millis(1));
    let mut buffer = [0; 8];
    let result = block_on(radio.receive(&mut buffer, Start::Now, timeout));
    assert_eq!(result, Err(Error::NoResponse));
    assert_eq!(filters(&chip), 1 << 0 | 1 << 10);

    block_on(radio.sleep()).unwrap();
    block_on(radio.wake()).unwrap();
    assert_eq!(chip.0.borrow().u32(PANADR), 0x1234_0002);
    assert_eq!(filters(&chip), 1 << 0 | 1 << 10);

    let (chip, _) = ready_radio(Config::default());
    assert_eq!(filters(&chip), 0);
}

fn start_timeout(micros: u64) -> Timeout {
    Timeout {
        start: Some(Duration::from_micros(micros)),
        ..Timeout::default()
    }
}

#[test]
fn receive_sets_the_preamble_timeout() {
    // With chunks of 8 and 32 symbols of 1017.63 ns.
    for (preamble_length, micros, chunks) in [
        (PreambleLength::Symbols64, 1000, 123),
        (PreambleLength::Symbols64, 0, 1),
        (PreambleLength::Symbols64, 533_520, 65_535),
        (PreambleLength::Symbols1024, 1000, 31),
    ] {
        let config = Config {
            preamble_length,
            ..Config::default()
        };
        let (chip, mut radio) = ready_radio(config);
        chip.air(Air::Events(1 << 21));
        let mut buffer = [0; 8];
        let result = block_on(radio.receive(&mut buffer, Start::Now, start_timeout(micros)));
        assert_eq!(result, Err(Error::Timeout));
        assert_eq!(chip.0.borrow().u16(PRE_TOC), chunks);
        let frame_timeout = chip.0.borrow().u32(SYS_CFG) & 1 << 9;
        assert_eq!(frame_timeout, 0);

        // Only for that call.
        chip.air(Air::Frame(b"hi".to_vec()));
        block_on(radio.receive(&mut buffer, Start::Now, None)).unwrap();
        assert_eq!(chip.0.borrow().u16(PRE_TOC), 0);
    }

    let (_, mut radio) = ready_radio(Config::default());
    let mut buffer = [0; 8];
    let result = block_on(radio.receive(&mut buffer, Start::Now, start_timeout(534_000)));
    assert_eq!(result, Err(Error::TimeoutTooLong));
}

#[test]
fn transmit_then_receive_sets_the_preamble_timeout() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 21));
    let mut buffer = [0; 8];
    let timeout = start_timeout(1000);
    let result = block_on(radio.transmit_then_receive(b"hi", Start::Now, &mut buffer, timeout));
    assert_eq!(result, Err(Error::Timeout));
    assert_eq!(chip.0.borrow().u16(PRE_TOC), 123);
}

#[test]
fn the_preamble_timeout_is_set_again_after_sleep() {
    let (chip, mut radio) = ready_radio(Config::default());
    chip.air(Air::Events(1 << 21));
    for _ in 0..2 {
        let mut buffer = [0; 8];
        let result = block_on(radio.receive(&mut buffer, Start::Now, start_timeout(1000)));
        assert_eq!(result, Err(Error::Timeout));
        assert_eq!(chip.0.borrow().u16(PRE_TOC), 123);
        block_on(radio.sleep()).unwrap();
        block_on(radio.wake()).unwrap();
    }
}

#[test]
fn a_preamble_timeout_turns_sniff_mode_off() {
    let (chip, mut radio) = ready_radio(Config {
        sniff_off_micros: 16,
        ..Config::default()
    });
    chip.air(Air::Frame(b"hi".to_vec()));
    let mut buffer = [0; 8];
    for (timeout, sniff) in [
        (Timeout::default(), [3, 16]),
        (start_timeout(1000), [0, 0]),
        (Timeout::default(), [3, 16]),
    ] {
        block_on(radio.receive(&mut buffer, Start::Now, timeout)).unwrap();
        assert_eq!(chip.0.borrow().get((0x11, 0x1a), 2), sniff);
    }
}

#[test]
fn temperature_uses_the_stored_reference() {
    let (chip, mut ready) = ready_radio(Config::default());
    for (reading, expected) in [(0x75, 22.0), (0x87, 40.9), (0x61, 1.0)] {
        chip.0.borrow_mut().temperature = reading;
        let temperature = block_on(ready.temperature()).unwrap().unwrap();
        assert!((temperature - expected).abs() < 0.01, "{temperature}");
    }

    let mut chip = Chip::new();
    chip.otp.remove(&0x09);
    let (_, mut blank) = radio(chip);
    block_on(blank.init(Config::default())).unwrap();
    assert_eq!(block_on(blank.temperature()), Ok(None));
}

#[test]
fn supply_voltage_uses_the_stored_reference() {
    let (chip, mut ready) = ready_radio(Config::default());
    for (reading, expected) in [(0x72, 3.0), (0x7c, 3.251), (0x54, 2.247)] {
        chip.0.borrow_mut().voltage = reading;
        let voltage = block_on(ready.supply_voltage()).unwrap().unwrap();
        assert!((voltage - expected).abs() < 0.001, "{voltage}");
    }

    let mut chip = Chip::new();
    chip.otp.remove(&0x08);
    let (_, mut blank) = radio(chip);
    block_on(blank.init(Config::default())).unwrap();
    assert_eq!(block_on(blank.supply_voltage()), Ok(None));
}

#[test]
fn recalibrates_after_20_degrees() {
    const RX_CAL_STS: (u8, u8) = (0x04, 0x20);
    const SEQ_CTRL: (u8, u8) = (0x11, 0x08);
    for (channel, restarts_pll) in [(Channel::Ch9, true), (Channel::Ch5, false)] {
        let (chip, mut radio) = ready_radio(Config {
            channel,
            ..Config::default()
        });
        for (reading, needed) in [(0x75 + 18, false), (0x75 + 19, true), (0x75 + 1, false)] {
            chip.0.borrow_mut().temperature = reading;
            chip.0.borrow_mut().set(SEQ_CTRL, &[0; 4]);
            assert_eq!(block_on(radio.recalibrate()), Ok(needed));
            let started = chip.0.borrow().u32(SEQ_CTRL) & 1 << 8 != 0;
            assert_eq!(started, needed && restarts_pll);
        }
        // It went down again since then.
        chip.0.borrow_mut().temperature = 0x75;
        assert_eq!(block_on(radio.recalibrate()), Ok(true));

        // Without a calibration, the radio is not usable.
        chip.0.borrow_mut().temperature = 0;
        chip.0.borrow_mut().calibrates = false;
        chip.0.borrow_mut().set(RX_CAL_STS, &[0]);
        let result = block_on(radio.recalibrate());
        assert_eq!(result, Err(Error::CalibrationFailed));
        let result = block_on(radio.transmit(b"x", Start::Now));
        assert_eq!(result, Err(Error::NotRunning));
    }
}
