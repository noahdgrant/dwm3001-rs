use core::fmt;

use crate::cipher::Cipher;
use crate::frame::{self, Buffer, Envelope, Frame, Kind};
use crate::keys::Keys;
use crate::message::{self, Action, Control, Report, Round, Schedule};
use crate::ranging::Intervals;
use crate::{
    Aes128, Params, ParamsError, RadioSettings, RangingResult, ReadError, SoftwareAes, Sts,
    TimeOfFlight,
};

/// The keys of a session. Both devices create the same one, and then a
/// [`Controller`](crate::Controller) or a [`Controlee`](crate::Controlee) from it.
///
/// `A` does the AES-128 for it. By default that is software, which takes long on a
/// microcontroller.
///
/// `Debug` and `defmt` do not show the keys.
#[derive(Clone)]
pub struct Session<A = SoftwareAes> {
    params: Params,
    slots_per_block: u32,
    keys: Keys,
    aes: A,
}

impl<A> fmt::Debug for Session<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("params", &self.params)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "defmt")]
impl<A> defmt::Format for Session<A> {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "Session {{ params: {}, .. }}", self.params);
    }
}

impl Session {
    /// Checks the parameters and derives the keys, with AES in software.
    pub fn new(params: Params) -> Result<Self, ParamsError> {
        Self::with_aes(params, SoftwareAes::default())
    }
}

impl<A: Aes128> Session<A> {
    /// Like [`new`](Session::new), but the session does all its AES with this. That can
    /// also be a `&mut` of something that you need again after the session.
    pub fn with_aes(params: Params, mut aes: A) -> Result<Self, ParamsError> {
        Ok(Self {
            slots_per_block: params.slots_per_block()?,
            keys: Keys::new(&params, &mut aes),
            params,
            aes,
        })
    }

    /// The parameters.
    pub const fn params(&self) -> &Params {
        &self.params
    }

    /// How to set up the radio.
    pub const fn radio_settings(&self) -> RadioSettings {
        self.params.radio_settings()
    }

    /// Key and V for the ranging frame in this slot of a round. They are the same in
    /// every round.
    pub(crate) fn sts(&self, slot: u8) -> Sts {
        self.keys.sts(&self.params, slot)
    }

    /// The controller's plan for the round in this block.
    pub(crate) fn schedule(&self, block: u32) -> Schedule {
        Schedule::new(block, self.params.result_report)
    }

    /// The control message, for slot 0.
    pub(crate) fn write_control(&mut self, schedule: &Schedule) -> Frame {
        let index = self.index(schedule.round(), 0);
        let Params {
            block_stride,
            addresses,
            ..
        } = self.params;
        self.write(Kind::Control, 0, index, |frame| {
            schedule.write(block_stride, addresses, frame);
        })
    }

    /// A control message that ends the session, for slot 0 of this block.
    pub(crate) fn write_stop(&mut self, block: u32) -> Frame {
        let index = self.index(Round { block, number: 0 }, 0);
        let Params {
            block_stride,
            addresses,
            ..
        } = self.params;
        self.write(Kind::Control, 0, index, |frame| {
            message::write_stop(block_stride, addresses.controlee, frame);
        })
    }

    /// Reads a control message. It says itself which round it is for.
    pub(crate) fn read_control(&mut self, frame: &[u8]) -> Result<Control, ReadError> {
        let mut buffer = frame::buffer();
        let (index, body) = self.read(Kind::Control, 0, frame, None, &mut buffer)?;
        let round = self.round_from(index).ok_or(ReadError::WrongIndex)?;
        let controlee = self.params.addresses.controlee;
        let (stride, action) = Action::read(body, round, controlee, self.params.slots_per_round)?;
        Ok(Control {
            round,
            stride,
            action,
        })
    }

    /// The measurement report.
    pub(crate) fn write_report(&mut self, schedule: &Schedule, controller: Intervals) -> Frame {
        let slot = schedule.report_slot();
        let index = self.index(schedule.round(), slot);
        let controlee = self.params.addresses.controlee;
        self.write(Kind::Report, slot, index, |frame| {
            message::write_report(controller, controlee, frame);
        })
    }

    /// Reads the measurement report of this round.
    pub(crate) fn read_report(
        &mut self,
        schedule: &Schedule,
        frame: &[u8],
    ) -> Result<Report, ReadError> {
        let slot = schedule.report_slot();
        let index = self.index(schedule.round(), slot);
        let mut buffer = frame::buffer();
        let (_, body) = self.read(Kind::Report, slot, frame, Some(index), &mut buffer)?;
        Report::read(body, self.params.addresses.controlee)
    }

    /// The result report, for the result slot of the schedule.
    pub(crate) fn write_result(
        &mut self,
        schedule: &Schedule,
        slot: u8,
        time: TimeOfFlight,
    ) -> Frame {
        let index = self.index(schedule.round(), slot);
        self.write(Kind::Result, slot, index, |frame| {
            message::write_result(time, frame);
        })
    }

    /// Reads the result report of this round.
    pub(crate) fn read_result(
        &mut self,
        schedule: &Schedule,
        slot: u8,
        frame: &[u8],
    ) -> Result<RangingResult, ReadError> {
        let index = self.index(schedule.round(), slot);
        let mut buffer = frame::buffer();
        let (_, body) = self.read(Kind::Result, slot, frame, Some(index), &mut buffer)?;
        RangingResult::read(body)
    }

    fn write(&mut self, kind: Kind, slot: u8, index: u32, body: impl FnOnce(&mut Frame)) -> Frame {
        let envelope = self.envelope(kind, slot);
        envelope.write(&mut self.cipher(), index, body)
    }

    fn read<'b>(
        &mut self,
        kind: Kind,
        slot: u8,
        frame: &[u8],
        index: Option<u32>,
        buffer: &'b mut Buffer,
    ) -> Result<(u32, &'b [u8]), ReadError> {
        let envelope = self.envelope(kind, slot);
        envelope.read(&mut self.cipher(), frame, index, buffer)
    }

    fn cipher(&mut self) -> Cipher<'_, A> {
        Cipher {
            aes: &mut self.aes,
            key: &self.keys.payload_key,
        }
    }

    /// The kind of message decides who sends it, and so the nonce.
    fn envelope(&self, kind: Kind, slot: u8) -> Envelope {
        let addresses = self.params.addresses;
        let (sender, receiver) = match kind {
            Kind::Control | Kind::Report => (addresses.controller, addresses.controlee),
            Kind::Result => (addresses.controlee, addresses.controller),
        };
        Envelope {
            session_id: self.params.session_id,
            kind,
            sender,
            receiver,
            slot,
        }
    }

    /// The running STS index of a slot. It counts all slots of the session, also
    /// unused ones, and wraps.
    pub(crate) fn index(&self, round: Round, slot: u8) -> u32 {
        let block = round.block.wrapping_mul(self.slots_per_block);
        let number = round
            .number
            .wrapping_mul(u32::from(self.params.slots_per_round));
        self.keys
            .initial_index
            .wrapping_add(block)
            .wrapping_add(number)
            .wrapping_add(slot.into())
    }

    /// Whether the STS index does not wrap before the end of this block.
    pub(crate) fn has_index(&self, block: u32) -> bool {
        let slots = (u64::from(block) + 1) * u64::from(self.slots_per_block);
        u64::from(self.keys.initial_index) + slots <= 1 << 32
    }

    /// The round that starts at this running STS index. This is right for the first
    /// 2^32 slots of the session: 99 days with slots of 2 ms.
    fn round_from(&self, index: u32) -> Option<Round> {
        let slots_per_round = u32::from(self.params.slots_per_round);
        let slots = index.wrapping_sub(self.keys.initial_index);
        let slot_in_block = slots % self.slots_per_block;
        let round = Round {
            block: slots / self.slots_per_block,
            number: slot_in_block / slots_per_round,
        };
        // The slots at the end of a block may be too few for another round.
        let fits = round.number < self.slots_per_block / slots_per_round;
        (fits && slot_in_block.is_multiple_of(slots_per_round)).then_some(round)
    }
}
