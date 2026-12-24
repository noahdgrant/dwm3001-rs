use core::fmt;

use crate::frame::{self, Envelope, Frame, Kind};
use crate::keys::Keys;
use crate::message::{self, Action, Control, Report, Round, Schedule};
use crate::ranging::Intervals;
use crate::{Params, ParamsError, RadioSettings, RangingResult, ReadError, Sts, TimeOfFlight};

/// The keys of a session. Both devices create the same one, and then a
/// [`Controller`](crate::Controller) or a [`Controlee`](crate::Controlee) from it.
///
/// `Debug` and `defmt` do not show the keys.
#[derive(Clone)]
pub struct Session {
    params: Params,
    slots_per_block: u32,
    keys: Keys,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("params", &self.params)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Session {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "Session {{ params: {}, .. }}", self.params);
    }
}

impl Session {
    /// Checks the parameters and derives the keys.
    pub fn new(params: Params) -> Result<Self, ParamsError> {
        Ok(Self {
            slots_per_block: params.slots_per_block()?,
            keys: Keys::new(&params),
            params,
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
    pub(crate) fn write_control(&self, schedule: &Schedule) -> Frame {
        let index = self.index(schedule.round(), 0);
        self.envelope(Kind::Control, 0).write(index, |frame| {
            schedule.write(self.params.block_stride, self.params.addresses, frame);
        })
    }

    /// A control message that ends the session, for slot 0 of this block.
    pub(crate) fn write_stop(&self, block: u32) -> Frame {
        let index = self.index(Round { block, number: 0 }, 0);
        self.envelope(Kind::Control, 0).write(index, |frame| {
            message::write_stop(
                self.params.block_stride,
                self.params.addresses.controlee,
                frame,
            );
        })
    }

    /// Reads a control message. It says itself which round it is for.
    pub(crate) fn read_control(&self, frame: &[u8]) -> Result<Control, ReadError> {
        let mut buffer = frame::buffer();
        let envelope = self.envelope(Kind::Control, 0);
        let (index, body) = envelope.read(frame, None, &mut buffer)?;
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
    pub(crate) fn write_report(&self, schedule: &Schedule, controller: Intervals) -> Frame {
        let slot = schedule.report_slot();
        let index = self.index(schedule.round(), slot);
        self.envelope(Kind::Report, slot).write(index, |frame| {
            message::write_report(controller, self.params.addresses.controlee, frame);
        })
    }

    /// Reads the measurement report of this round.
    pub(crate) fn read_report(
        &self,
        schedule: &Schedule,
        frame: &[u8],
    ) -> Result<Report, ReadError> {
        let slot = schedule.report_slot();
        let index = self.index(schedule.round(), slot);
        let mut buffer = frame::buffer();
        let envelope = self.envelope(Kind::Report, slot);
        let (_, body) = envelope.read(frame, Some(index), &mut buffer)?;
        Report::read(body, self.params.addresses.controlee)
    }

    /// The result report, for the result slot of the schedule.
    pub(crate) fn write_result(&self, schedule: &Schedule, slot: u8, time: TimeOfFlight) -> Frame {
        let index = self.index(schedule.round(), slot);
        self.envelope(Kind::Result, slot)
            .write(index, |frame| message::write_result(time, frame))
    }

    /// Reads the result report of this round.
    pub(crate) fn read_result(
        &self,
        schedule: &Schedule,
        slot: u8,
        frame: &[u8],
    ) -> Result<RangingResult, ReadError> {
        let index = self.index(schedule.round(), slot);
        let mut buffer = frame::buffer();
        let envelope = self.envelope(Kind::Result, slot);
        let (_, body) = envelope.read(frame, Some(index), &mut buffer)?;
        RangingResult::read(body)
    }

    /// The kind of message decides who sends it, and so the nonce.
    fn envelope(&self, kind: Kind, slot: u8) -> Envelope<'_> {
        let addresses = self.params.addresses;
        let (sender, receiver) = match kind {
            Kind::Control | Kind::Report => (addresses.controller, addresses.controlee),
            Kind::Result => (addresses.controlee, addresses.controller),
        };
        Envelope {
            key: &self.keys.payload_key,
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
