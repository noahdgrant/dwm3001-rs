//! What both devices have to agree on before a session.

use core::fmt;

use crate::ParamsError;
use crate::time::{HORIZON, RSTU};

/// The parameters of a session with one controller and one controlee.
///
/// Both devices need the same ones, except for [`block_stride`](Self::block_stride)
/// and [`result_report`](Self::result_report). The protocol does not exchange them:
/// your application has to, for example over Bluetooth LE.
///
/// Some parameters have only one value here: double-sided two-way ranging with a
/// deferred report, static STS, no round hopping, and the radio settings in
/// [`RadioSettings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Params {
    /// Tells sessions apart.
    pub session_id: u32,
    /// Radio channel.
    pub channel: Channel,
    /// Preamble code.
    pub preamble_code: PreambleCode,
    /// The two devices.
    pub addresses: Addresses,
    /// Start-of-frame delimiter.
    pub sfd: Sfd,
    /// Send the PHY header at 6.81 Mb/s instead of 850 kb/s.
    pub fast_header: bool,
    /// Length of a slot in units of 1/1200 ms (RSTU). 2400 is 2 ms.
    ///
    /// A slot has to hold a frame of up to 180 µs, and then the work of both devices
    /// until the next slot starts. That depends on the devices and is not checked, so be
    /// careful with less than 2 ms.
    pub slot_rstu: u16,
    /// Length of a block in milliseconds. There is one distance per block.
    pub block_ms: u32,
    /// Length of a round in slots. All together may take up to 4.3 seconds.
    pub slots_per_round: u16,
    /// The first half of the STS's V.
    pub v_upper: VUpper,
    /// How many blocks to skip after each block with a round. Only the controller
    /// uses this, and tells the controlee.
    pub block_stride: u8,
    /// Whether the controlee sends the time of flight back. Only the controller uses
    /// this, and tells the controlee. But the controlee also needs `false` here if
    /// the round has only 5 slots.
    pub result_report: bool,
}

/// The short addresses of the two devices.
///
/// They must be different. 0xffff stands for everyone and is not allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Addresses {
    /// The device that starts each round.
    pub controller: u16,
    /// The device that answers.
    pub controlee: u16,
}

/// The first 8 bytes of V, the counter block of the scrambled timestamp sequence
/// (STS), in the order in which they go into V.
///
/// They consist of the vendor ID (2 bytes) and the static STS IV (6 bytes) of the
/// session. In which order is an open question: public sources disagree. That is why
/// this takes the bytes as they are.
///
/// The `-VUPPER` option of Qorvo's CLI firmware takes these 8 bytes in the same order. It
/// shows the first 6 as the IV and the last 2 as the vendor ID. No phone was tried yet, and
/// it may give the bytes of each part in another order. Try these orders:
///
/// 1. IV, vendor ID
/// 2. IV reversed, vendor ID reversed
/// 3. vendor ID, IV
/// 4. vendor ID reversed, IV
///
/// If the order is wrong, the controlee hears the control messages, but
/// the radio accepts no ranging frame.
///
/// `Debug` and `defmt` do not show the bytes.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct VUpper(pub [u8; 8]);

impl fmt::Debug for VUpper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VUpper(..)")
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for VUpper {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "VUpper(..)");
    }
}

/// Radio channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Channel {
    /// 6489.6 MHz.
    Ch5 = 5,
    /// 7987.2 MHz.
    Ch9 = 9,
}

/// Preamble code, for a mean pulse repetition frequency of 64 MHz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum PreambleCode {
    /// Code 9.
    Code9 = 9,
    /// Code 10.
    Code10 = 10,
    /// Code 11.
    Code11 = 11,
    /// Code 12.
    Code12 = 12,
}

/// Start-of-frame delimiter, 8 symbols long.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Sfd {
    /// Number 0, from 802.15.4a: 0 +1 0 −1 +1 0 0 −1.
    Ieee802154a = 0,
    /// Number 2, from 802.15.4z: −1 −1 −1 +1 −1 −1 +1 −1.
    #[default]
    Ieee802154z = 2,
}

/// How to set up the radio for a session. Get it from
/// [`Session::radio_settings`](crate::Session::radio_settings).
///
/// A round has two kinds of frames, so the radio has to switch in between:
///
/// - Control messages and reports are ordinary data frames without an STS (SP0). The
///   radio adds the 16-bit checksum (FCS) of 802.15.4 and checks it.
/// - Ranging frames are only an STS, without header and data (SP3). Before each one,
///   sent or received, load the [`Sts`](crate::Sts) of its slot.
///
/// The PHY header is the standard one, not one for longer frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct RadioSettings {
    /// Radio channel.
    pub channel: Channel,
    /// Preamble code, for sending and receiving.
    pub preamble_code: PreambleCode,
    /// Length of the preamble in symbols: 64.
    pub preamble_symbols: u16,
    /// Start-of-frame delimiter.
    pub sfd: Sfd,
    /// Send the PHY header at 6.81 Mb/s instead of 850 kb/s.
    pub fast_header: bool,
    /// Data rate in kb/s: 6810.
    pub data_kbps: u16,
    /// Length of the STS in the ranging frames, in units of 512 chips (about 1 µs):
    /// 64, in one segment.
    pub sts_units: u16,
}

impl Params {
    /// Parameters with the protocol's defaults for the rest: slots of 2 ms, blocks of
    /// 200 ms, rounds of 30 slots, the SFD of 802.15.4z, a PHY header at 850 kb/s,
    /// zeros for V, no skipped blocks, and a result report.
    pub const fn new(
        session_id: u32,
        channel: Channel,
        preamble_code: PreambleCode,
        addresses: Addresses,
    ) -> Self {
        Self {
            session_id,
            channel,
            preamble_code,
            addresses,
            sfd: Sfd::Ieee802154z,
            fast_header: false,
            slot_rstu: 2400,
            block_ms: 200,
            slots_per_round: 30,
            v_upper: VUpper([0; 8]),
            block_stride: 0,
            result_report: true,
        }
    }

    /// Checks the parameters, and returns the number of slots in a block.
    pub(crate) fn slots_per_block(&self) -> Result<u32, ParamsError> {
        const BROADCAST: u16 = 0xffff;
        let Addresses {
            controller,
            controlee,
        } = self.addresses;
        if controller == controlee || controller == BROADCAST || controlee == BROADCAST {
            return Err(ParamsError::Address);
        }
        if self.slot_rstu == 0 || self.block_ms == 0 {
            return Err(ParamsError::ZeroDuration);
        }
        if self.slots_per_round < if self.result_report { 6 } else { 5 } {
            return Err(ParamsError::RoundTooShort);
        }
        let slots = u64::from(self.block_ms) * 1200 / u64::from(self.slot_rstu);
        let round = u64::from(self.slots_per_round) * self.slot_rctu();
        if u64::from(self.slots_per_round) > slots || round > HORIZON {
            return Err(ParamsError::RoundTooLong);
        }
        u32::try_from(slots).map_err(|_| ParamsError::BlockTooLong)
    }

    /// The length of a slot.
    pub(crate) fn slot_rctu(&self) -> u64 {
        u64::from(self.slot_rstu) * RSTU
    }

    /// The length of a block.
    pub(crate) fn block_rctu(&self) -> u64 {
        u64::from(self.block_ms) * 1200 * RSTU
    }

    /// From one block with a round to the next one, for the controller.
    pub(crate) fn turn_rctu(&self) -> u64 {
        self.blocks_rctu(self.block_stride)
    }

    /// The length of a block and the `stride` that are skipped after it. Years are long
    /// enough, so this does not overflow.
    pub(crate) fn blocks_rctu(&self, stride: u8) -> u64 {
        self.block_rctu().saturating_mul(u64::from(stride) + 1)
    }

    /// What goes into the keys, so that they differ if the devices disagree.
    pub(crate) fn digest_input(&self) -> [u8; 17] {
        // Rounded down. This always fits: it is less than the 16-bit `slot_rstu`.
        let micros = (u32::from(self.slot_rstu) * 5 / 6) as u16;
        let [m0, m1] = micros.to_be_bytes();
        let [s0, s1, s2, s3] = self.session_id.to_be_bytes();
        [
            2, // Double-sided two-way ranging, deferred.
            0, // Static STS.
            0, // One controlee.
            self.channel as u8,
            m0,
            m1,
            0, // 16-bit FCS.
            3, // Ranging frames are SP3.
            self.preamble_code as u8,
            self.sfd as u8,
            0, // 6.81 Mb/s.
            1, // Preamble of 64 symbols.
            3, // A constant.
            s0,
            s1,
            s2,
            s3,
        ]
    }

    pub(crate) const fn radio_settings(&self) -> RadioSettings {
        RadioSettings {
            channel: self.channel,
            preamble_code: self.preamble_code,
            preamble_symbols: 64,
            sfd: self.sfd,
            fast_header: self.fast_header,
            data_kbps: 6810,
            sts_units: 64,
        }
    }
}
