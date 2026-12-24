use core::num::NonZeroU32;

use crate::ranging::Intervals;
use crate::step::{Cause, End, Failure, Failures, Limits, Message, Outcome, RoundReport, Step};
use crate::time::{Moment, Slots};
use crate::{Aes128, FrameStart, RangingResult, Rmarker, Session, SoftwareAes};

/// The device that starts each round.
///
/// Take the next [`step`](Self::step), do it with the radio, and
/// [`report`](Self::report) how it went. Then take the next one, and so on.
///
/// Blocks follow each other exactly by the radio's clock, so it must not stop. If a
/// step comes too late, say so: the controller then skips to a later block. But do not
/// fall behind by more than 4 seconds: the clock wraps, so a time that is long over looks
/// like one in the future. Then make a new controller. A controlee finds it again.
#[derive(Clone, Debug)]
pub struct Controller<A = SoftwareAes> {
    session: Session<A>,
    failures: Failures,
    /// How many rounds may still start, if there is a limit.
    rounds_left: Option<u32>,
    /// Why the next control message has to end the session.
    stop: Option<End>,
    /// A moment that is over or about to come.
    now: Moment,
    /// This block, or the next one if its round has not started.
    block: u32,
    /// The start of that block.
    start: Moment,
    phase: Phase,
}

/// The message that is next.
#[derive(Clone, Copy, Debug)]
enum Phase {
    /// `issued` means that the caller knows this step. Then `end` is what the message
    /// says, and does not change any more.
    Control {
        issued: bool,
        end: Option<End>,
    },
    Initiation,
    Response {
        sent: Rmarker,
    },
    Final {
        sent: Rmarker,
        received: Rmarker,
    },
    Report(Intervals),
    Result {
        slot: u8,
    },
    Finished(End),
}

const NEXT_ROUND: Phase = Phase::Control {
    issued: false,
    end: None,
};

impl<A: Aes128> Controller<A> {
    /// Starts a session, with block 0 at `start`. That can be up to 4 seconds ahead.
    pub fn new(session: Session<A>, limits: Limits, start: FrameStart) -> Self {
        let start = Moment::first(start.0);
        let mut controller = Self {
            session,
            failures: Failures::new(limits.failed_rounds),
            rounds_left: limits.rounds.map(NonZeroU32::get),
            stop: None,
            now: start,
            block: 0,
            start,
            phase: NEXT_ROUND,
        };
        controller.check_index();
        controller
    }

    /// Ends the session with the next control message. A round that has started goes on
    /// until its end.
    ///
    /// The session is over when [`step`](Self::step) returns [`Step::Finished`].
    pub fn stop(&mut self) {
        self.stop.get_or_insert(End::Stopped);
    }

    /// What to do next. Until the [`report`](Self::report) this returns the same again.
    pub fn step(&mut self) -> Step {
        if let Phase::Control { issued: false, .. } = self.phase {
            if let Some(until) = self.now.stop_before(self.start) {
                return Step::Wait {
                    until: until.instant(),
                };
            }
            self.phase = Phase::Control {
                issued: true,
                end: self.stop,
            };
        }

        let schedule = self.session.schedule(self.block);
        let slots = Slots {
            round_start: self.start,
            length: self.session.params().slot_rctu(),
        };
        let send_sts = |slot| Step::SendSts {
            sts: self.session.sts(slot),
            at: slots.send(slot),
        };
        match self.phase {
            Phase::Control { end, .. } => Step::Send {
                frame: match end {
                    Some(_) => self.session.write_stop(self.block),
                    None => self.session.write_control(&schedule),
                },
                at: FrameStart(self.start.instant()).rmarker(),
            },
            Phase::Initiation => send_sts(schedule.initiation_slot()),
            Phase::Response { .. } => Step::ReceiveSts {
                sts: self.session.sts(schedule.response_slot()),
                window: slots.receive(schedule.response_slot()),
            },
            Phase::Final { .. } => send_sts(schedule.final_slot()),
            Phase::Report(times) => Step::Send {
                frame: self.session.write_report(&schedule, times),
                at: slots.send(schedule.report_slot()),
            },
            Phase::Result { slot } => Step::Receive {
                window: slots.receive(slot),
            },
            Phase::Finished(end) => Step::Finished(end),
        }
    }

    /// Reports how the last [`step`](Self::step) went. Returns how the round went, if it
    /// is over.
    ///
    /// An outcome that does not fit the step makes the round fail.
    pub fn report(&mut self, outcome: Outcome<'_>) -> Option<RoundReport> {
        let failed = |message| {
            Err(Failure {
                message,
                cause: Cause::of(outcome),
            })
        };
        let schedule = self.session.schedule(self.block);
        let result = match (self.phase, outcome) {
            (Phase::Finished(_), _) => return None,
            (Phase::Control { issued: false, .. }, _) => {
                if let Some(until) = self.now.stop_before(self.start) {
                    self.now = until;
                }
                return None;
            }
            (Phase::Control { end: Some(end), .. }, outcome) => {
                match outcome {
                    Outcome::Sent { .. } => self.phase = Phase::Finished(end),
                    _ => self.finish_round(true),
                }
                return None;
            }
            (Phase::Control { .. }, Outcome::Sent { .. }) => {
                if let Some(left) = &mut self.rounds_left {
                    *left -= 1;
                    if *left == 0 {
                        self.stop.get_or_insert(End::Done);
                    }
                }
                self.phase = Phase::Initiation;
                return None;
            }
            (Phase::Control { .. }, _) => failed(Message::Control),
            (Phase::Initiation, Outcome::Sent { at }) => {
                self.phase = Phase::Response { sent: at };
                return None;
            }
            (Phase::Initiation, _) => failed(Message::Initiation),
            (Phase::Response { sent }, Outcome::ReceivedSts { at }) => {
                self.phase = Phase::Final { sent, received: at };
                return None;
            }
            (Phase::Response { .. }, _) => failed(Message::Response),
            (Phase::Final { sent, received }, Outcome::Sent { at }) => {
                match Intervals::of_controller(sent, received, at) {
                    Some(times) => {
                        self.phase = Phase::Report(times);
                        return None;
                    }
                    None => Err(Failure {
                        message: Message::Final,
                        cause: Cause::Timestamps,
                    }),
                }
            }
            (Phase::Final { .. }, _) => failed(Message::Final),
            (Phase::Report(_), Outcome::Sent { .. }) => match schedule.result_slot() {
                Some(slot) => {
                    self.phase = Phase::Result { slot };
                    return None;
                }
                None => Ok(RangingResult::default()),
            },
            (Phase::Report(_), _) => failed(Message::Report),
            (Phase::Result { slot }, Outcome::Received { frame, .. }) => self
                .session
                .read_result(&schedule, slot, frame)
                .map_err(|error| Failure {
                    message: Message::Result,
                    cause: Cause::Invalid(error),
                }),
            (Phase::Result { .. }, _) => failed(Message::Result),
        };

        let block = self.block;
        self.finish_round(result.is_err());
        Some(RoundReport { block, result })
    }

    fn finish_round(&mut self, failed: bool) {
        if self.failures.add(failed) {
            self.phase = Phase::Finished(End::Failed);
        } else {
            self.next_round();
        }
    }

    /// Goes on with the next block that the stride leaves.
    fn next_round(&mut self) {
        self.now = self.start;
        self.start = self.start.plus(self.session.params().turn_rctu());
        match self.next_block() {
            Some(block) => {
                self.block = block;
                self.phase = NEXT_ROUND;
                self.check_index();
            }
            None => self.phase = Phase::Finished(End::IndexUsedUp),
        }
    }

    /// The next block, if its STS indices do not wrap. Some controlees could not find the
    /// session any more after that.
    fn next_block(&self) -> Option<u32> {
        let turn = u32::from(self.session.params().block_stride) + 1;
        let block = self.block.checked_add(turn)?;
        self.session.has_index(block).then_some(block)
    }

    /// Ends the session with this block if it is the last one.
    fn check_index(&mut self) {
        if self.next_block().is_none() {
            self.stop.get_or_insert(End::IndexUsedUp);
        }
    }
}
