//! What the messages say.

use core::f32::consts::PI;

use crate::frame::Frame;
use crate::{Addresses, Intervals, ReadError, TimeOfFlight};

/// Message types of the ranging frames, in a control message. The other types are
/// those of [`Kind`](crate::frame::Kind).
const INITIATION: u8 = 0;
const RESPONSE: u8 = 1;
const FINAL: u8 = 2;
const CONTROL: u8 = 3;
const REPORT: u8 = 4;
const RESULT: u8 = 5;
/// Control update. Reserved.
const UPDATE: u8 = 6;
/// How many entries of a control message can be for one controlee.
const MAX_ENTRIES: u8 = 6;

/// In an entry of a control message: the controller sends in this slot.
const FROM_CONTROLLER: u32 = 1;
/// In an entry of a control message: the device must stop.
const STOP: u32 = 1 << 29;

/// In a measurement report.
const HOPPING: u8 = 1 << 0;
const ROUND_PRESENT: u8 = 1 << 1;

/// In a result report.
const TIME_OF_FLIGHT: u8 = 1 << 0;
const AZIMUTH: u8 = 1 << 1;
const ELEVATION: u8 = 1 << 2;
const MERIT: u8 = 1 << 3;
const NEGATIVE_TIME_OF_FLIGHT: u8 = 1 << 4;

/// A round of the session.
///
/// The controller uses round 0 of a block. A [`Control`] message can tell of another
/// one, if the controller hops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Round {
    pub(crate) block: u32,
    pub(crate) number: u32,
}

impl Round {
    /// The block, counted from the start of the session.
    pub const fn block(self) -> u32 {
        self.block
    }

    /// The round in the block.
    pub const fn number(self) -> u32 {
        self.number
    }
}

/// Which slot of a round each frame is in.
///
/// Slots count from the start of the round. The control message is always in slot 0.
/// The controller gets this from [`Session::schedule`](crate::Session::schedule), the
/// controlee from [`Session::read_control`](crate::Session::read_control).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Schedule {
    round: Round,
    initiation: u8,
    response: u8,
    last: u8,
    report: u8,
    result: Option<u8>,
}

impl Schedule {
    pub(crate) fn new(block: u32, result_report: bool) -> Self {
        Self {
            round: Round { block, number: 0 },
            initiation: 1,
            response: 2,
            last: 3,
            report: 4,
            result: result_report.then_some(5),
        }
    }

    /// The round.
    pub const fn round(&self) -> Round {
        self.round
    }

    /// The slot of the ranging initiation, the first ranging frame. The controller
    /// sends it.
    pub const fn initiation_slot(&self) -> u8 {
        self.initiation
    }

    /// The slot of the ranging response, the second ranging frame. The controlee
    /// sends it.
    pub const fn response_slot(&self) -> u8 {
        self.response
    }

    /// The slot of the ranging final, the third ranging frame. The controller sends
    /// it.
    pub const fn final_slot(&self) -> u8 {
        self.last
    }

    /// The slot of the measurement report. The controller sends it.
    pub const fn report_slot(&self) -> u8 {
        self.report
    }

    /// The slot of the result report. The controlee sends it, unless this is `None`.
    pub const fn result_slot(&self) -> Option<u8> {
        self.result
    }

    /// Writes the control message for this schedule.
    pub(crate) fn write(&self, stride: u8, addresses: Addresses, frame: &mut Frame) {
        let Addresses {
            controller,
            controlee,
        } = addresses;
        let count = if self.result.is_some() { 5 } else { 4 };
        frame.push(&[count, 0, stride]);
        for (role, slot, address, kind) in [
            (FROM_CONTROLLER, self.initiation, controller, INITIATION),
            (0, self.response, controlee, RESPONSE),
            (FROM_CONTROLLER, self.last, controller, FINAL),
            (FROM_CONTROLLER, self.report, controller, REPORT),
        ] {
            frame.push(&entry(role, slot, address, kind));
        }
        if let Some(slot) = self.result {
            frame.push(&entry(0, slot, controlee, RESULT));
        }
    }
}

fn entry(flags: u32, slot: u8, address: u16, kind: u8) -> [u8; 4] {
    (flags | u32::from(slot) << 1 | u32::from(address) << 9 | u32::from(kind) << 25).to_le_bytes()
}

/// Writes a control message that stops a controlee.
pub(crate) fn write_stop(stride: u8, controlee: u16, frame: &mut Frame) {
    frame.push(&[1, 0, stride]);
    frame.push(&entry(STOP, 0, controlee, 0));
}

/// A control message, which starts a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Control {
    /// The round that it starts.
    pub round: Round,
    /// How many blocks the controller skips after this one.
    pub stride: u8,
    /// What the controlee has to do.
    pub action: Action,
}

/// What a control message asks a controlee to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Action {
    /// Take part in this round.
    Range(Schedule),
    /// Leave the session. Do not answer.
    Stop,
    /// Nothing in this round: it does not have a slot for every frame that ranging
    /// with this controlee takes. The session goes on.
    Wait,
}

impl Action {
    pub(crate) fn read(
        body: &[u8],
        round: Round,
        controlee: u16,
        slots_per_round: u16,
    ) -> Result<(u8, Self), ReadError> {
        let (&[count, _, stride], rest) = body.split_first_chunk().ok_or(ReadError::BadMessage)?;
        let entries = rest
            .get(..usize::from(count) * 4)
            .ok_or(ReadError::BadMessage)?;

        let mut stop = false;
        let mut previous_slot = 0;
        // The type, and for updates also the sender, of the last entry for me.
        let mut previous_order = None;
        let mut mine = 0;
        let mut slots = [None; RESULT as usize + 1];
        for bytes in entries.as_chunks().0 {
            let entry = u32::from_le_bytes(*bytes);
            let from_controller = entry & FROM_CONTROLLER != 0;
            let slot = (entry >> 1) as u8;
            let address = (entry >> 9) as u16;
            let kind = (entry >> 25 & 0xf) as u8;

            if entry & STOP != 0 {
                stop |= address == controlee;
                continue;
            }
            if slot <= previous_slot || u16::from(slot) >= slots_per_round {
                return Err(ReadError::BadMessage);
            }
            previous_slot = slot;
            if from_controller && address == controlee {
                return Err(ReadError::BadMessage);
            }
            if kind > UPDATE || !from_controller && address != controlee {
                continue;
            }
            // Each type once, in order. Only an update can come from both sides, first
            // from the controller.
            let order = (kind, kind == UPDATE && !from_controller);
            mine += 1;
            if previous_order.is_some_and(|previous| order <= previous) || mine > MAX_ENTRIES {
                return Err(ReadError::BadMessage);
            }
            previous_order = Some(order);
            if kind == UPDATE {
                continue;
            }
            let sender_fits = match kind {
                INITIATION | FINAL | REPORT => from_controller,
                RESPONSE | RESULT => !from_controller,
                CONTROL.. => false,
            };
            if !sender_fits {
                return Err(ReadError::BadMessage);
            }
            slots[usize::from(kind)] = Some(slot);
        }

        let action = match slots {
            _ if stop => Self::Stop,
            [
                Some(initiation),
                Some(response),
                Some(last),
                _,
                Some(report),
                result,
            ] => Self::Range(Schedule {
                round,
                initiation,
                response,
                last,
                report,
                result,
            }),
            _ => Self::Wait,
        };
        Ok((stride, action))
    }
}

/// A measurement report, with the times of the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Report {
    /// The times of the controller, for [`time_of_flight`](crate::time_of_flight).
    pub controller: Intervals,
    /// Whether the controller changes the round from block to block. This crate does
    /// not support that: listen all the time for the next control message, and take
    /// the round from there.
    pub hopping: bool,
}

/// Writes a measurement report for one controlee.
pub(crate) fn write_report(times: Intervals, controlee: u16, frame: &mut Frame) {
    const ONE_ENTRY: u8 = 1 << 2;
    frame.push(&[ROUND_PRESENT | ONE_ENTRY]);
    // Without hopping, the next round is always round 0.
    frame.push(&0_u16.to_le_bytes());
    frame.push(&times.round_trip.to_le_bytes());
    frame.push(&controlee.to_le_bytes());
    frame.push(&times.reply.to_le_bytes());
}

impl Report {
    pub(crate) fn read(body: &[u8], controlee: u16) -> Result<Self, ReadError> {
        let mut reader = Reader(body);
        let [control] = reader.take()?;
        if control & ROUND_PRESENT != 0 {
            let _next_round: [u8; 2] = reader.take()?;
        }
        let round_trip = u32::from_le_bytes(reader.take()?);

        // The first reply, and the one for this controlee.
        let mut first = None;
        let mut mine = None;
        for _ in 0..control >> 2 {
            let address = u16::from_le_bytes(reader.take()?);
            let reply = u32::from_le_bytes(reader.take()?);
            first.get_or_insert(reply);
            if address == controlee {
                mine.get_or_insert(reply);
            }
        }
        let (Some(first), Some(reply)) = (first, mine) else {
            return Err(ReadError::NotInReport);
        };

        // The round trip is that of the first controlee. All replies end with the same
        // frame, so the others follow from it.
        let round_trip = (u64::from(round_trip) + u64::from(first))
            .checked_sub(reply.into())
            .and_then(|round_trip| u32::try_from(round_trip).ok())
            .ok_or(ReadError::BadMessage)?;
        Ok(Self {
            controller: Intervals { round_trip, reply },
            hopping: control & HOPPING != 0,
        })
    }
}

/// A result report: what the controlee measured.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct RangingResult {
    /// The time of flight. Some devices send zero if it is negative.
    pub time_of_flight: Option<TimeOfFlight>,
    /// The horizontal angle at which the controlee sees the controller.
    pub azimuth: Option<Angle>,
    /// The vertical angle at which the controlee sees the controller.
    pub elevation: Option<Angle>,
}

/// An angle of arrival.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Angle {
    /// The angle in radians.
    pub radians: f32,
    /// How good it is, from 0 to 255 (figure of merit), if the controlee sent that.
    pub merit: Option<u8>,
}

/// Writes a result report with the time of flight, if there is one.
pub(crate) fn write_result(time: Option<TimeOfFlight>, frame: &mut Frame) {
    let Some(time) = time else {
        return frame.push(&[0]);
    };
    // Zero for a negative one. The field for those may be an extension that not
    // everyone knows.
    let time = u32::try_from(time.rctu()).unwrap_or(0);
    frame.push(&[TIME_OF_FLIGHT]);
    frame.push(&time.to_le_bytes());
}

impl RangingResult {
    pub(crate) fn read(body: &[u8]) -> Result<Self, ReadError> {
        let mut reader = Reader(body);
        let [control] = reader.take()?;
        let mut time_of_flight = None;
        if control & TIME_OF_FLIGHT != 0 {
            let time = u32::from_le_bytes(reader.take()?);
            time_of_flight = Some(TimeOfFlight::positive(time));
        }
        let mut angle = |present, half_turn: f32| {
            if control & present == 0 {
                return Ok(None);
            }
            let raw = i16::from_le_bytes(reader.take()?);
            let merit = if control & MERIT != 0 {
                let [merit] = reader.take()?;
                Some(merit)
            } else {
                None
            };
            let radians = f32::from(raw) * PI / half_turn;
            Ok(Some(Angle { radians, merit }))
        };
        let azimuth = angle(AZIMUTH, 32767.0)?;
        let elevation = angle(ELEVATION, 65534.0)?;
        if control & NEGATIVE_TIME_OF_FLIGHT != 0 {
            let magnitude = u32::from_le_bytes(reader.take()?);
            // The other field is zero then. If not, they contradict each other.
            time_of_flight = time_of_flight
                .filter(|time| time.rctu() == 0)
                .map(|_| TimeOfFlight::negative(magnitude));
        }
        Ok(Self {
            time_of_flight,
            azimuth,
            elevation,
        })
    }
}

/// Reads fields one after the other. Bytes that are left over are fine.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], ReadError> {
        let (&bytes, rest) = self.0.split_first_chunk().ok_or(ReadError::BadMessage)?;
        self.0 = rest;
        Ok(bytes)
    }
}
