use core::num::NonZeroU32;

use crate::message::{Action, Control, Round, Schedule};
use crate::ranging::{Intervals, time_of_flight};
use crate::step::{Cause, End, Failure, Failures, Message, Outcome, RoundReport, Step};
use crate::time::{HORIZON, Moment, Slots, drift, window};
use crate::{Aes128, Instant, RangingResult, Rmarker, Session, SoftwareAes, TimeOfFlight};

/// The device that answers.
///
/// Take the next [`step`](Self::step), do it with the radio, and
/// [`report`](Self::report) how it went. Then take the next one, and so on.
///
/// It finds the controller by itself, at any time in the session. It takes its timing
/// from every control message anew, so the clocks need not agree. When it does not hear
/// the controller any more for a few rounds, it searches again.
///
/// The radio's clock must not stop. If a step comes too late, say so.
///
/// While it follows the controller, it ignores control messages for any other round, such
/// as recorded ones. But while it searches it takes any that is authentic, and with static
/// STS a recorded one is.
#[derive(Clone, Debug)]
pub struct Controlee<A = SoftwareAes> {
    session: Session<A>,
    failures: Failures,
    /// A moment that is over.
    now: Moment,
    /// `None` until the first control message.
    next: Option<NextRound>,
    phase: Phase,
}

/// After this many rounds without a control message, search for one.
const MAX_MISSED: u32 = 4;

/// Where the next control message should be.
#[derive(Clone, Copy, Debug)]
struct NextRound {
    block: u32,
    /// The start of the block.
    start: Moment,
    /// From the last control message.
    stride: u8,
    /// How many rounds in a row had no control message.
    missed: u32,
    /// Too little is known to wait for the right moment.
    lost: bool,
    /// What was wrong with something else that came in at the right time.
    problem: Option<Cause>,
}

/// The message that is next.
#[derive(Clone, Copy, Debug)]
enum Phase {
    Control,
    Round {
        schedule: Schedule,
        start: Moment,
        stage: Stage,
    },
    Finished(End),
}

/// Where a round is after its control message.
#[derive(Clone, Copy, Debug)]
enum Stage {
    Initiation,
    Response { received: Rmarker },
    Final { received: Rmarker, sent: Rmarker },
    Report(Intervals),
    Result { slot: u8, time: TimeOfFlight },
}

impl NextRound {
    /// How far the clocks can have drifted apart since the last control message.
    fn margin(&self, session: &Session<impl Aes128>) -> u64 {
        let turn = session.params().blocks_rctu(self.stride);
        let silence = turn.saturating_mul(u64::from(self.missed) + 1);
        // The cap only matters if hours pass between rounds.
        drift(silence).min(HORIZON / 4)
    }

    /// Until when to search for this round, at any place in its block.
    fn search_end(&self, session: &Session<impl Aes128>) -> Moment {
        let params = session.params();
        self.start
            .plus(params.block_rctu())
            .plus(params.slot_rctu())
    }

    /// A controller that keeps running sends for this round at this time, whatever it
    /// skipped before.
    fn expects(&self, round: Round) -> bool {
        round.block() == self.block && round.number() == 0
    }

    /// Goes on by one's own clock.
    fn advance(&mut self, session: &Session<impl Aes128>) {
        self.block = self.block.wrapping_add(u32::from(self.stride) + 1);
        self.start = self.start.plus(session.params().blocks_rctu(self.stride));
        self.problem = None;
    }

    /// Goes on after a round without a control message.
    fn miss(&mut self, session: &Session<impl Aes128>) {
        self.advance(session);
        self.missed = self.missed.saturating_add(1);
        self.lost |= self.missed >= MAX_MISSED;
    }
}

impl<A: Aes128> Controlee<A> {
    /// Joins a session, which may already run. It goes on until the controller stops it.
    ///
    /// The controller says so only once. So give a limit of failed rounds in a row, in
    /// case the controlee misses it. Every time in which a round should have come counts,
    /// also if it was too late to listen. The time before it first hears the controller
    /// does not: if that takes too long, stop calling it.
    pub fn new(session: Session<A>, failed_rounds: Option<NonZeroU32>) -> Self {
        Self {
            session,
            failures: Failures::new(failed_rounds),
            now: Moment::first(Instant::from_rctu(0)),
            next: None,
            phase: Phase::Control,
        }
    }

    /// What to do next. Until the [`report`](Self::report) this returns the same again.
    pub fn step(&mut self) -> Step {
        match self.phase {
            Phase::Finished(end) => Step::Finished(end),
            Phase::Control => {
                let Some(next) = &self.next else {
                    return Step::Search { until: None };
                };
                if next.lost {
                    let end = next.search_end(&self.session);
                    let until = self.now.stop_before(end).unwrap_or(end);
                    return Step::Search {
                        until: Some(until.instant()),
                    };
                }
                if let Some(until) = self.now.stop_before(next.start) {
                    return Step::Wait {
                        until: until.instant(),
                    };
                }
                Step::Receive {
                    window: window(next.start, next.margin(&self.session)),
                }
            }
            Phase::Round {
                schedule,
                start,
                stage,
            } => self.round_step(&schedule, start, stage),
        }
    }

    fn round_step(&mut self, schedule: &Schedule, start: Moment, stage: Stage) -> Step {
        let slots = Slots {
            round_start: start,
            length: self.session.params().slot_rctu(),
        };
        let receive_sts = |slot| Step::ReceiveSts {
            sts: self.session.sts(slot),
            window: slots.receive(slot),
        };
        match stage {
            Stage::Initiation => receive_sts(schedule.initiation_slot()),
            Stage::Response { .. } => Step::SendSts {
                sts: self.session.sts(schedule.response_slot()),
                at: slots.send(schedule.response_slot()),
            },
            Stage::Final { .. } => receive_sts(schedule.final_slot()),
            Stage::Report(_) => Step::Receive {
                window: slots.receive(schedule.report_slot()),
            },
            Stage::Result { slot, time } => Step::Send {
                frame: self.session.write_result(schedule, slot, time),
                at: slots.send(slot),
            },
        }
    }

    /// Reports how the last [`step`](Self::step) went. Returns how the round went, as soon
    /// as the time of flight is known or the round failed.
    ///
    /// An outcome that does not fit the step makes the round fail.
    pub fn report(&mut self, outcome: Outcome<'_>) -> Option<RoundReport> {
        match self.phase {
            Phase::Finished(_) => None,
            Phase::Control => self.report_control(outcome),
            Phase::Round {
                schedule,
                start,
                stage,
            } => {
                let failed = |message| {
                    Err(Failure {
                        message,
                        cause: Cause::of(outcome),
                    })
                };
                let next = match (stage, outcome) {
                    (Stage::Initiation, Outcome::ReceivedSts { at }) => {
                        Ok(Stage::Response { received: at })
                    }
                    (Stage::Initiation, _) => failed(Message::Initiation),
                    (Stage::Response { received }, Outcome::Sent { at }) => {
                        Ok(Stage::Final { received, sent: at })
                    }
                    (Stage::Response { .. }, _) => failed(Message::Response),
                    (Stage::Final { received, sent }, Outcome::ReceivedSts { at }) => {
                        Intervals::of_controlee(received, sent, at)
                            .map(Stage::Report)
                            .ok_or(Failure {
                                message: Message::Final,
                                cause: Cause::Timestamps,
                            })
                    }
                    (Stage::Final { .. }, _) => failed(Message::Final),
                    (Stage::Report(times), Outcome::Received { frame, .. }) => {
                        match self.session.read_report(&schedule, frame) {
                            Ok(report) => {
                                let time = time_of_flight(report.controller, times);
                                return Some(self.measured(schedule, start, time, report.hopping));
                            }
                            Err(error) => Err(Failure {
                                message: Message::Report,
                                cause: Cause::Invalid(error),
                            }),
                        }
                    }
                    (Stage::Report(_), _) => failed(Message::Report),
                    // The caller has the time of flight already, so a failure changes
                    // nothing.
                    (Stage::Result { .. }, _) => {
                        self.phase = Phase::Control;
                        return None;
                    }
                };
                match next {
                    Ok(stage) => {
                        self.phase = Phase::Round {
                            schedule,
                            start,
                            stage,
                        };
                        None
                    }
                    Err(failure) => Some(self.failed(schedule.round().block(), failure)),
                }
            }
        }
    }

    fn report_control(&mut self, outcome: Outcome<'_>) -> Option<RoundReport> {
        let control = match outcome {
            Outcome::Received { at, frame } => match self.session.read_control(frame) {
                Ok(control) => Ok((control, at.frame_start().0)),
                Err(error) => Err(Cause::Invalid(error)),
            },
            _ => Err(Cause::of(outcome)),
        };
        let Some(mut next) = self.next else {
            if let Ok((control, at)) = control {
                self.follow(control, Moment::first(at));
            }
            return None;
        };

        if next.lost {
            match control {
                Ok((control, at)) => self.follow(control, self.now.closest(at)),
                Err(Cause::Nothing | Cause::TooLate) => {
                    let end = next.search_end(&self.session);
                    if let Some(until) = self.now.stop_before(end) {
                        self.now = until;
                        return None;
                    }
                    self.now = end;
                    return Some(self.miss(next, Cause::Nothing));
                }
                // Something else came. Go on until the same time.
                Err(_) => {}
            }
            return None;
        }

        if let Some(until) = self.now.stop_before(next.start) {
            self.now = until;
            return None;
        }
        // Anything but the right message does not end the window.
        next.problem = Some(match control {
            Ok((control, at)) if next.expects(control.round) => {
                self.follow(control, self.now.closest(at));
                return None;
            }
            Ok(_) => Cause::OtherRound,
            Err(cause @ (Cause::Invalid(_) | Cause::Damaged)) => cause,
            Err(cause) => {
                self.now = next.start;
                // Rather tell what came than that nothing else did.
                return Some(self.miss(next, next.problem.unwrap_or(cause)));
            }
        });
        self.next = Some(next);
        None
    }

    /// Reports a round without a control message, and goes on.
    fn miss(&mut self, mut next: NextRound, cause: Cause) -> RoundReport {
        let block = next.block;
        next.miss(&self.session);
        self.next = Some(next);
        let message = Message::Control;
        self.failed(block, Failure { message, cause })
    }

    /// Does what an authentic control message says, which started at `start`.
    fn follow(&mut self, control: Control, start: Moment) {
        self.now = start;
        let params = self.session.params();
        let slots = u64::from(control.round.number()) * u64::from(params.slots_per_round);
        let mut next = NextRound {
            block: control.round.block(),
            start: start.minus(slots * params.slot_rctu()),
            stride: control.stride,
            missed: 0,
            lost: false,
            problem: None,
        };
        next.advance(&self.session);
        self.next = Some(next);
        self.phase = match control.action {
            Action::Range(schedule) => Phase::Round {
                schedule,
                start,
                stage: Stage::Initiation,
            },
            Action::Stop => Phase::Finished(End::Stopped),
            Action::Wait => Phase::Control,
        };
    }

    fn measured(
        &mut self,
        schedule: Schedule,
        start: Moment,
        time: TimeOfFlight,
        hopping: bool,
    ) -> RoundReport {
        self.failures.add(false);
        if let Some(next) = &mut self.next {
            // The next round can be anywhere in its block.
            next.lost |= hopping;
        }
        match schedule.result_slot() {
            Some(slot) => {
                self.phase = Phase::Round {
                    schedule,
                    start,
                    stage: Stage::Result { slot, time },
                }
            }
            None => self.phase = Phase::Control,
        }
        RoundReport {
            block: schedule.round().block(),
            result: Ok(RangingResult {
                time_of_flight: Some(time),
                ..RangingResult::default()
            }),
        }
    }

    fn failed(&mut self, block: u32, failure: Failure) -> RoundReport {
        self.phase = if self.failures.add(true) {
            Phase::Finished(End::Failed)
        } else {
            Phase::Control
        };
        RoundReport {
            block,
            result: Err(failure),
        }
    }
}
