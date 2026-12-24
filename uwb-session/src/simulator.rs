//! Tests of whole sessions: two devices with clocks of their own, and the air between
//! them.

extern crate std;

use core::num::NonZeroU32;
use std::boxed::Box;
use std::collections::VecDeque;
use std::vec;
use std::vec::Vec;

use crate::message::Round;
use crate::tests::{Random, report_with_body, round_params, standard_control};
use crate::*;

/// True time in units of 2^-20 RCTU, for clocks that differ by fractions of an RCTU.
type Time = i128;

const UNIT: Time = 1 << 20;
const MICROSECOND: Time = 63_898 * UNIT;
const MILLISECOND: Time = 63_897_600 * UNIT;
const SECOND: Time = 1000 * MILLISECOND;
/// How long after the start of its preamble a frame still gets noticed.
const LATEST_DETECTION: Time = 40 * MICROSECOND;
const PREAMBLE: Time = 72 * 508 * 128 * UNIT;

#[derive(Clone, Copy)]
struct Clock {
    /// What it shows at time 0.
    offset: Time,
    /// How much too fast it is.
    ppb: Time,
}

impl Clock {
    fn show(self, time: Time) -> Instant {
        let local = self.offset + (time + time * self.ppb / 1_000_000_000) / UNIT;
        Instant::from_rctu(local as u64)
    }

    /// The true time closest to `now` at which this clock shows `at`.
    fn when(self, at: Instant, now: Time) -> Time {
        let ahead = Time::from(at.since(self.show(now)));
        let ahead = if ahead < 1 << 39 {
            ahead
        } else {
            ahead - (1 << 40)
        };
        now + ahead * UNIT * 1_000_000_000 / (1_000_000_000 + self.ppb)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Content {
    Data(Vec<u8>),
    Sts(Sts),
}

/// A frame on the air. Times are those at the sender.
#[derive(Clone, Debug)]
struct Sent {
    start: Time,
    /// 0 is the controller, 1 the controlee, 2 someone else.
    from: usize,
    content: Content,
}

enum Machine {
    Controller(Controller),
    Controlee(Controlee),
}

impl Machine {
    fn step(&mut self) -> Step {
        match self {
            Self::Controller(machine) => {
                let step = machine.step();
                assert_eq!(machine.step(), step);
                step
            }
            Self::Controlee(machine) => {
                let step = machine.step();
                assert_eq!(machine.step(), step);
                step
            }
        }
    }

    fn report(&mut self, outcome: Outcome<'_>) -> Option<RoundReport> {
        match self {
            Self::Controller(machine) => machine.report(outcome),
            Self::Controlee(machine) => machine.report(outcome),
        }
    }
}

struct Device {
    clock: Clock,
    machine: Machine,
    step: Step,
    /// When the radio and the processor are free for the next step.
    ready: Time,
    /// The start of the last frame it heard, to hear each only once.
    heard: Time,
    reports: Vec<RoundReport>,
    end: Option<End>,
    searches: usize,
}

/// Decides if a frame gets lost.
type Loss = Box<dyn FnMut(&Sent) -> bool>;

struct World {
    devices: [Device; 2],
    air: VecDeque<Sent>,
    /// All frames that the two sent.
    log: Vec<Sent>,
    /// The time of flight.
    flight: Time,
    loss: Loss,
}

/// How long a device takes between two steps.
const WORK: Time = 1_300 * MICROSECOND;

fn frame_length(content: &Content) -> Time {
    match content {
        Content::Data(_) => 180 * MICROSECOND,
        Content::Sts(_) => 141 * MICROSECOND,
    }
}

fn limits(failed_rounds: u32, rounds: u32) -> Limits {
    Limits {
        failed_rounds: NonZeroU32::new(failed_rounds),
        rounds: NonZeroU32::new(rounds),
    }
}

struct Setup {
    params: Params,
    clocks: [Clock; 2],
    metres: f64,
    /// When the controlee starts. The controller starts at 0, and block 0 1 ms later.
    joins: Time,
    /// Of the controller.
    limits: Limits,
    /// Of the controlee.
    failed_rounds: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            params: round_params(),
            clocks: [
                Clock {
                    offset: 1_000_000,
                    ppb: 20_000,
                },
                Clock {
                    offset: (1 << 40) - 5_000_000,
                    ppb: -20_000,
                },
            ],
            metres: 7.5,
            joins: 0,
            limits: Limits::default(),
            failed_rounds: 0,
        }
    }
}

impl Setup {
    fn start(self) -> World {
        let session = Session::new(self.params).unwrap();
        let [first, second] = self.clocks;
        let failed_rounds = NonZeroU32::new(self.failed_rounds);
        let block_0 = FrameStart(first.show(MILLISECOND));
        let device = |clock, ready, mut machine: Machine| Device {
            clock,
            step: machine.step(),
            machine,
            ready,
            heard: -SECOND,
            reports: vec![],
            end: None,
            searches: 0,
        };
        World {
            devices: [
                device(
                    first,
                    0,
                    Machine::Controller(Controller::new(session.clone(), self.limits, block_0)),
                ),
                device(
                    second,
                    self.joins,
                    Machine::Controlee(Controlee::new(session, failed_rounds)),
                ),
            ],
            air: VecDeque::new(),
            log: vec![],
            flight: (self.metres / 299_702_547.0 * 63_897_600_000.0 * UNIT as f64) as Time,
            loss: Box::new(|_| false),
        }
    }
}

/// What a device could do next, and when.
enum Next {
    /// Happens, whatever the other one does.
    Certain(Time),
    /// Gives up then, if nothing comes in before.
    Listening {
        from: Time,
        until: Time,
    },
    Never,
}

impl World {
    fn next(&self, who: usize) -> Next {
        let device = &self.devices[who];
        let when = |at| device.clock.when(at, device.ready);
        match &device.step {
            Step::Send { at, .. } | Step::SendSts { at, .. } => {
                Next::Certain(when(at.0) - PREAMBLE)
            }
            Step::Wait { until } => Next::Certain(when(*until)),
            Step::Receive { window } | Step::ReceiveSts { window, .. } => Next::Listening {
                from: when(window.open),
                until: when(window.close),
            },
            Step::Search { until } => Next::Listening {
                from: device.ready,
                until: until.map_or(Time::MAX, when),
            },
            Step::Finished(_) => Next::Never,
        }
    }

    /// The first frame that this device notices.
    fn heard(&self, who: usize, from: Time, until: Time) -> Option<&Sent> {
        let device = &self.devices[who];
        self.air.iter().find(|frame| {
            let start = frame.start + self.flight;
            let detected = start + 10 * MICROSECOND;
            frame.from != who
                && frame.start > device.heard
                && start + LATEST_DETECTION >= from
                && detected <= until
        })
    }

    fn report(&mut self, who: usize, outcome: Outcome<'_>, ready: Time) {
        let device = &mut self.devices[who];
        device.ready = ready;
        device.reports.extend(device.machine.report(outcome));
        device.step = device.machine.step();
        match device.step {
            Step::Finished(end) => device.end = Some(end),
            Step::Search { .. } => device.searches += 1,
            _ => {}
        }
    }

    /// When the next thing happens, and to which device.
    fn next_event(&self) -> Option<(Time, usize)> {
        let mut first: Option<(Time, usize)> = None;
        for who in 0..2 {
            let time = match self.next(who) {
                Next::Certain(time) => time,
                Next::Listening { until, .. } => until,
                Next::Never => continue,
            };
            // A frame in the air may be for a device that listens past the next event.
            let time = match self.next(who) {
                Next::Listening { from, until } => self
                    .heard(who, from, until)
                    .map_or(time, |frame| frame.start),
                _ => time,
            };
            if first.is_none_or(|(earliest, _)| time < earliest) {
                first = Some((time, who));
            }
        }
        first.filter(|(time, _)| *time < Time::MAX)
    }

    /// Lets one step of a device happen, which it does at `time`.
    fn advance(&mut self, (time, who): (Time, usize)) {
        let device = &self.devices[who];
        let clock = device.clock;
        let ready = device.ready;
        match (device.step.clone(), self.next(who)) {
            (Step::Wait { .. }, _) => self.report(who, Outcome::Waited, time.max(ready)),
            (Step::Send { at, .. } | Step::SendSts { at, .. }, _) if time < ready => {
                let _ = at;
                self.report(who, Outcome::TooLate, ready);
            }
            (Step::Send { at, .. } | Step::SendSts { at, .. }, _) => {
                let content = match device.step.clone() {
                    Step::Send { frame, .. } => Content::Data(frame.to_vec()),
                    Step::SendSts { sts, .. } => Content::Sts(sts),
                    _ => unreachable!(),
                };
                // Like the DW3110, which starts every 512 RCTU.
                let at = Rmarker(Instant::from_rctu(at.0.rctu() & !511));
                let start = clock.when(at.0, ready) - PREAMBLE;
                let frame = Sent {
                    start,
                    from: who,
                    content,
                };
                let done = start + frame_length(&frame.content) + WORK;
                self.log.push(frame.clone());
                if !(self.loss)(&frame) {
                    let place = self.air.partition_point(|other| other.start <= start);
                    self.air.insert(place, frame);
                }
                self.report(who, Outcome::Sent { at }, done);
            }
            (step, Next::Listening { from, until }) => {
                if until < ready && !matches!(step, Step::Search { .. }) {
                    self.report(who, Outcome::TooLate, ready);
                } else if let Some(frame) = self.heard(who, from.max(ready), until).cloned() {
                    self.devices[who].heard = frame.start;
                    let at = Rmarker(clock.show(frame.start + self.flight + PREAMBLE));
                    let done = frame.start + frame_length(&frame.content) + WORK;
                    let outcome = match (&step, &frame.content) {
                        (Step::ReceiveSts { sts, .. }, Content::Sts(sent)) if sts == sent => {
                            Outcome::ReceivedSts { at }
                        }
                        (Step::Receive { .. } | Step::Search { .. }, Content::Data(frame)) => {
                            Outcome::Received { at, frame }
                        }
                        _ => Outcome::Damaged,
                    };
                    self.report(who, outcome, done);
                } else {
                    self.report(who, Outcome::Nothing, until.max(ready));
                }
            }
            _ => unreachable!(),
        }
        while self
            .air
            .front()
            .is_some_and(|frame| frame.start < time - SECOND)
        {
            self.air.pop_front();
        }
    }

    fn run_until(&mut self, end: Time) {
        while let Some(event) = self.next_event()
            && event.0 < end
        {
            self.advance(event);
        }
    }

    fn controller(&mut self) -> &mut Controller {
        match &mut self.devices[0].machine {
            Machine::Controller(machine) => machine,
            Machine::Controlee(_) => unreachable!(),
        }
    }

    /// The blocks with a measurement on this device. Checks their distance.
    fn measured(&self, who: usize) -> Vec<u32> {
        let expected = self.flight as f64 / UNIT as f64;
        let good = |report: &RoundReport| {
            let time = report.result.ok()?.time_of_flight.unwrap();
            let error = time.rctu() as f64 - expected;
            assert!(error.abs() < 3.0, "{report:?}, not {expected}");
            Some(report.block)
        };
        self.devices[who].reports.iter().filter_map(good).collect()
    }

    fn failures(&self, who: usize) -> Vec<(u32, Failure)> {
        let failed = |report: &RoundReport| Some((report.block, report.result.err()?));
        self.devices[who]
            .reports
            .iter()
            .filter_map(failed)
            .collect()
    }
}

fn is_control(frame: &Sent) -> bool {
    matches!(&frame.content, Content::Data(bytes) if bytes.len() == 65)
}

fn failure(message: Message, cause: Cause) -> Failure {
    Failure { message, cause }
}

/// Blocks from `first` to `last`, with `step - 1` skipped in between.
fn blocks(first: u32, last: u32, step: usize) -> Vec<u32> {
    (first..=last).step_by(step).collect()
}

#[test]
fn distances_are_right_whatever_the_clocks_show() {
    let mut random = Random(0x0bad_cafe_1234_5678);
    for metres in [0.0, 0.3, 7.5, 100.0] {
        for ppb in [
            [0, 0],
            [20_000, -20_000],
            [-20_000, 20_000],
            [20_000, 20_000],
        ] {
            let clocks = ppb.map(|ppb| Clock {
                offset: Time::from(random.next() << 8),
                ppb,
            });
            // The clocks wrap after 17 s.
            let mut world = Setup {
                metres,
                clocks,
                ..Setup::default()
            }
            .start();
            world.run_until(20 * SECOND);
            assert_eq!(world.measured(0), blocks(0, 99, 1));
            assert_eq!(world.measured(1), blocks(0, 99, 1));
        }
    }
}

#[test]
fn frames_start_in_their_slots() {
    let mut world = Setup {
        metres: 30.0,
        ..Setup::default()
    }
    .start();
    let clocks = world.devices.each_ref().map(|device| device.clock);
    let session = Session::new(round_params()).unwrap();
    world.run_until(20 * SECOND);

    let slot = 2 * MILLISECOND;
    let mut control_start = 0;
    let mut previous = [None; 2];
    for (at, frame) in world.log.iter().enumerate() {
        let number = at % 6;
        assert_eq!(frame.from, usize::from([2, 5].contains(&number)));
        if number == 0 {
            control_start = frame.start;
        }
        // In the receiver's time, from when the control message reached it or it sent it.
        let clock = clocks[1 - frame.from];
        let flight = if frame.from == 0 { 0 } else { world.flight };
        let elapsed = |time| Time::from(clock.show(time).since(clock.show(control_start)));
        let late = elapsed(frame.start + flight) * UNIT - slot * number as Time;
        let range = if number == 0 {
            0..1
        } else {
            0..10 * MICROSECOND
        };
        assert!(range.contains(&late), "frame {at}: {late}");

        // The STS is that of the slot.
        if let Content::Sts(sts) = &frame.content {
            assert_eq!(*sts, session.sts(number as u8));
        }

        // The controller keeps to the grid. Rounding is at most 512 RCTU.
        if number == 0 {
            let start = clocks[0].show(frame.start);
            if let Some(previous) = previous[0].replace(start) {
                let error = start.since(previous) as i64 - 12_779_520_000;
                assert!(error.abs() <= 520, "{error}");
            }
        }
    }
}

#[test]
fn the_controlee_can_join_at_any_time() {
    for (joins, first) in [
        (-SECOND, 0),
        (150 * MILLISECOND, 1),
        (3_202 * MILLISECOND, 17),
    ] {
        let mut world = Setup {
            joins,
            ..Setup::default()
        }
        .start();
        // The controller gives no result for the rounds without the controlee.
        world.run_until(6 * SECOND);
        assert_eq!(world.measured(0), blocks(first, 29, 1));
        assert_eq!(world.measured(1), blocks(first, 29, 1));
        let missed = failure(Message::Response, Cause::Nothing);
        let expected: Vec<_> = (0..first).map(|block| (block, missed)).collect();
        assert_eq!(world.failures(0), expected);
        assert_eq!(world.failures(1), []);
        // The last one starts in a round. It hears a ranging frame, and goes on.
        assert_eq!(world.devices[1].searches, usize::from(first == 17));
    }
}

#[test]
fn lost_control_messages_cost_only_their_rounds() {
    for stride in [0, 3] {
        for lost in 1..=9 {
            let params = Params {
                block_stride: stride,
                ..round_params()
            };
            let mut world = Setup {
                params,
                ..Setup::default()
            }
            .start();
            let turn = u32::from(stride) + 1;
            // From the third round on.
            let mut count = 0;
            world.loss = Box::new(move |frame| {
                count += usize::from(is_control(frame));
                is_control(frame) && (3..3 + lost).contains(&count)
            });
            world.run_until(Time::from(turn) * 4 * SECOND);

            let last = 19 * turn;
            let resumed = (2 + lost as u32) * turn;
            let mut expected = blocks(0, turn, turn as usize);
            expected.extend(blocks(resumed, last, turn as usize));
            assert_eq!(world.measured(0), expected, "{stride} {lost}");
            assert_eq!(world.measured(1), expected, "{stride} {lost}");
            let missing: Vec<_> = blocks(2 * turn, resumed - 1, turn as usize)
                .into_iter()
                .map(|block| (block, failure(Message::Control, Cause::Nothing)))
                .collect();
            let reported = world.failures(1);
            if lost <= 3 {
                assert_eq!(reported, missing, "{stride} {lost}");
                assert_eq!(world.devices[1].searches, 0);
            } else {
                // The controller can come back before the search for a round is over.
                assert!(missing.starts_with(&reported), "{stride} {lost}");
                assert!(reported.len() + 1 >= missing.len());
                assert!(world.devices[1].searches > 0);
            }
        }
    }
}

#[test]
fn a_lost_frame_ends_the_round_for_both() {
    use Message::*;
    let nothing = |message| Some(failure(message, Cause::Nothing));
    for (slot, controller, controlee) in [
        (1, nothing(Response), nothing(Initiation)),
        (2, nothing(Response), nothing(Final)),
        (3, nothing(Result), nothing(Final)),
        (4, nothing(Result), nothing(Report)),
        // The controlee has the distance, and does not know that this got lost.
        (5, nothing(Result), None),
    ] {
        let mut world = Setup::default().start();
        let mut seen = 0;
        // The second round.
        world.loss = Box::new(move |_| {
            seen += 1;
            seen == 7 + slot
        });
        world.run_until(SECOND);
        for (who, expected) in [(0, controller), (1, controlee)] {
            let expected: Vec<_> = expected.map(|failure| (1, failure)).into_iter().collect();
            assert_eq!(world.failures(who), expected, "slot {slot}");
            assert_eq!(world.devices[who].reports.len(), 5);
        }
        // Nobody sends in a round after it failed.
        let in_round =
            |frame: &&Sent| (200 * MILLISECOND..400 * MILLISECOND).contains(&frame.start);
        let sent = world.log.iter().filter(in_round).count();
        // The controller does not know that the final frame got lost.
        assert_eq!(sent, if slot == 3 { 5 } else { slot + 1 });
    }
}

#[test]
fn a_noisy_channel_does_not_stop_the_session() {
    let mut random = Random(0x1357_9bdf_0246_8ace);
    let mut world = Setup::default().start();
    world.loss = Box::new(move |_| random.next().is_multiple_of(3));
    world.run_until(200 * SECOND);
    let [controller, controlee] = [0, 1].map(|who| world.measured(who));
    // 2/3 to the power of 6 is 0.09. The search costs a few more.
    assert!(
        (50..120).contains(&controller.len()),
        "{}",
        controller.len()
    );
    assert!(controlee.len() > controller.len());
    assert!(controller.iter().all(|block| controlee.contains(block)));
    assert!(world.devices[1].searches > 0);
}

#[test]
fn the_controller_can_stop_the_session() {
    // In the middle of a round, and before a control message that was already given out.
    for (steps, last) in [(16, 1), (24, 2)] {
        let mut world = Setup::default().start();
        for _ in 0..steps {
            let event = world.next_event().unwrap();
            world.advance(event);
        }
        world.controller().stop();
        world.run_until(10 * SECOND);
        assert_eq!(world.measured(0), blocks(0, last, 1), "{steps}");
        assert_eq!(world.measured(1), blocks(0, last, 1));
        for device in &world.devices {
            assert_eq!(device.end, Some(End::Stopped));
            assert_eq!(device.step, Step::Finished(End::Stopped));
        }
        // The last one, once.
        assert_eq!(world.log.len(), 6 * (last as usize + 1) + 1);
    }
}

#[test]
fn limits_end_the_session() {
    // The controlee hears about the end after three rounds, also if one failed.
    let setup = || Setup {
        limits: limits(0, 3),
        failed_rounds: 9,
        ..Setup::default()
    };
    let mut world = setup().start();
    let mut seen = 0;
    world.loss = Box::new(move |_| {
        seen += 1;
        seen == 8
    });
    world.run_until(10 * SECOND);
    assert_eq!(world.measured(0), [0, 2]);
    assert_eq!(world.devices[0].end, Some(End::Done));
    assert_eq!(world.devices[1].end, Some(End::Stopped));

    // If it misses that, its own limit counts, also while it searches.
    let mut world = setup().start();
    world.loss =
        Box::new(|frame| matches!(&frame.content, Content::Data(bytes) if bytes.len() == 49));
    world.run_until(10 * SECOND);
    assert_eq!(world.devices[1].end, Some(End::Failed));
    let missing = failure(Message::Control, Cause::Nothing);
    let expected: Vec<_> = (3..12).map(|block| (block, missing)).collect();
    assert_eq!(world.failures(1), expected);

    // After too many failed rounds the controller ends without a word.
    let mut world = Setup {
        limits: limits(4, 0),
        joins: 3600 * SECOND,
        ..Setup::default()
    }
    .start();
    world.run_until(10 * SECOND);
    assert_eq!(world.failures(0).len(), 4);
    assert_eq!(world.devices[0].end, Some(End::Failed));
    assert_eq!(world.log.len(), 4 * 2);

    // Failures that are not in a row do not count.
    let mut world = Setup {
        limits: limits(2, 0),
        failed_rounds: 2,
        ..Setup::default()
    }
    .start();
    let mut count = 0_u32;
    world.loss = Box::new(move |frame| {
        count += u32::from(is_control(frame));
        is_control(frame) && count.is_multiple_of(2)
    });
    world.run_until(4 * SECOND);
    assert_eq!(world.measured(0), blocks(0, 18, 2));
}

#[test]
fn a_restarted_controller_is_found_again() {
    // At another time in the block, or at the same one, where only the block is wrong.
    for (shift, cause, first) in [(77, Cause::Nothing, 3), (0, Cause::OtherRound, 4)] {
        let mut world = Setup::default().start();
        world.run_until(1900 * MILLISECOND);
        let time = 2 * SECOND + shift * MILLISECOND;
        let device = &mut world.devices[0];
        // Of a clock that is 20 ppm fast.
        let start = FrameStart(device.clock.show(time + MILLISECOND - 40 * MICROSECOND));
        let session = Session::new(round_params()).unwrap();
        let mut machine = Machine::Controller(Controller::new(session, Limits::default(), start));
        device.step = machine.step();
        device.machine = machine;
        device.ready = time;
        device.reports.clear();
        world.devices[1].reports.clear();
        world.run_until(6 * SECOND);

        // Four rounds until it searches, and then it takes the first one that comes.
        let failed = failure(Message::Control, cause);
        let expected: Vec<_> = (10..14).map(|block| (block, failed)).collect();
        assert_eq!(world.failures(1), expected);
        assert_eq!(world.measured(1), blocks(first, 19, 1));
        assert_eq!(world.measured(0), blocks(first, 19, 1));
    }
}

#[test]
fn missed_turns_skip_whole_blocks() {
    let params = Params {
        block_stride: 1,
        ..round_params()
    };
    let mut world = Setup {
        params,
        ..Setup::default()
    }
    .start();
    world.run_until(900 * MILLISECOND);
    // Busy from 0.9 s to 2 s. The rounds of the blocks 6 and 8 do not take place.
    world.devices[0].ready = 2 * SECOND;
    world.run_until(4 * SECOND);
    let late = failure(Message::Control, Cause::TooLate);
    assert_eq!(world.failures(0), [(6, late), (8, late)]);
    let mut expected = blocks(0, 4, 2);
    expected.extend(blocks(10, 18, 2));
    assert_eq!(world.measured(0), expected);
    assert_eq!(world.measured(1), expected);

    // The same for the controlee. Late rounds count as failed ones.
    for (failed_rounds, end) in [(3, None), (2, Some(End::Failed))] {
        let mut world = Setup {
            failed_rounds,
            ..Setup::default()
        }
        .start();
        world.run_until(850 * MILLISECOND);
        world.devices[1].ready = 1_300 * MILLISECOND;
        world.run_until(4 * SECOND);
        assert_eq!(world.failures(1), [(5, late), (6, late)]);
        assert_eq!(world.devices[1].end, end);
        assert_eq!(world.measured(1).len(), if end.is_none() { 18 } else { 5 });
    }

    // And for the controller.
    let mut world = Setup {
        limits: limits(2, 0),
        ..Setup::default()
    }
    .start();
    world.run_until(850 * MILLISECOND);
    world.devices[0].ready = 1_300 * MILLISECOND;
    world.run_until(4 * SECOND);
    assert_eq!(world.devices[0].end, Some(End::Failed));
}

#[test]
fn a_late_step_ends_the_round() {
    let mut world = Setup::default().start();
    world.run_until(200 * MILLISECOND);
    // Ready only 1 ms after the response should start.
    while !matches!(world.devices[1].step, Step::SendSts { .. }) {
        let event = world.next_event().unwrap();
        world.advance(event);
    }
    world.devices[1].ready += 2 * MILLISECOND;
    world.run_until(SECOND);
    let late = failure(Message::Response, Cause::TooLate);
    assert_eq!(world.failures(1), [(1, late)]);
    let nothing = failure(Message::Response, Cause::Nothing);
    assert_eq!(world.failures(0), [(1, nothing)]);
    assert_eq!(world.measured(0).len(), 4);
}

/// Puts a frame of someone else on the air.
fn inject(world: &mut World, start: Time, bytes: &[u8]) {
    let frame = Sent {
        start,
        from: 2,
        content: Content::Data(bytes.to_vec()),
    };
    let place = world.air.partition_point(|other| other.start <= start);
    world.air.insert(place, frame);
}

#[test]
fn forged_control_messages_change_nothing() {
    let mut session = Session::new(round_params()).unwrap();
    let mut forged = session.write_control(&session.schedule(1000)).to_vec();
    forged[40] ^= 1;

    // While it searches: it goes on, and hears the real one.
    let mut world = Setup::default().start();
    inject(&mut world, -5 * MILLISECOND, &forged);
    world.devices[1].ready = -10 * MILLISECOND;
    world.run_until(2 * SECOND);
    assert_eq!(world.measured(1), blocks(0, 9, 1));
    assert_eq!(world.failures(1), []);

    // Just before the real one: that round is lost, but the timing stays.
    let mut world = Setup::default().start();
    world.run_until(300 * MILLISECOND);
    inject(&mut world, 401 * MILLISECOND - 15 * MICROSECOND, &forged);
    world.run_until(2 * SECOND);
    let invalid = Cause::Invalid(ReadError::NotAuthentic);
    assert_eq!(world.failures(1), [(2, failure(Message::Control, invalid))]);
    assert_eq!(world.measured(1).len(), 9);
    assert_eq!(world.devices[1].searches, 0);
}

#[test]
fn a_wide_window_goes_on_after_a_wrong_frame() {
    // It opens 30 ms early.
    let params = Params {
        block_ms: 3000,
        block_stride: 99,
        ..round_params()
    };
    let mut session = Session::new(params).unwrap();
    let mut forged = session.write_control(&session.schedule(100)).to_vec();
    forged[40] ^= 1;
    let recorded = session.write_control(&session.schedule(0));
    let mut world = Setup {
        params,
        ..Setup::default()
    }
    .start();
    world.run_until(250 * SECOND);
    // The clocks are 12 ms apart by then, and the controller's is 6 ms fast.
    for (before, frame) in [(20, &forged[..]), (15, &recorded)] {
        inject(&mut world, 300 * SECOND - before * MILLISECOND, frame);
    }
    world.run_until(310 * SECOND);
    assert_eq!(world.measured(1), [0, 100]);
    assert_eq!(world.failures(1), []);
}

/// Static STS cannot tell a recorded message from a new one, but the session has to
/// survive it.
#[test]
fn the_session_survives_replayed_control_messages() {
    let mut session = Session::new(round_params()).unwrap();
    let recorded = session.write_control(&session.schedule(1000));

    // Just before the real one: that round is lost, and nothing else.
    let mut world = Setup::default().start();
    world.run_until(200 * MILLISECOND);
    inject(&mut world, 401 * MILLISECOND - 15 * MICROSECOND, &recorded);
    world.run_until(6 * SECOND);
    let other = failure(Message::Control, Cause::OtherRound);
    assert_eq!(world.failures(1), [(2, other)]);
    assert_eq!(world.measured(1).len(), 29);
    assert_eq!(world.devices[1].searches, 0);

    // While it searches it cannot know better. But it finds back.
    let mut world = Setup {
        joins: 300 * MILLISECOND,
        ..Setup::default()
    }
    .start();
    inject(&mut world, 350 * MILLISECOND, &recorded);
    world.run_until(6 * SECOND);
    assert!(world.failures(1).iter().any(|(block, _)| *block >= 1000));
    let measured = world.measured(1);
    assert!(measured.iter().all(|block| *block < 1000));
    assert!(measured.ends_with(&blocks(9, 29, 1)), "{measured:?}");
}

#[test]
fn hours_do_not_add_up_an_error() {
    let params = Params {
        block_ms: 1500,
        ..round_params()
    };
    let mut world = Setup {
        params,
        ..Setup::default()
    }
    .start();
    world.run_until(4 * 3600 * SECOND - SECOND);
    assert_eq!(world.measured(0), blocks(0, 9599, 1));
    assert_eq!(world.measured(1), blocks(0, 9599, 1));
    // The controller's grid has only its own clock error, not one from rounding.
    let last = world.log[9599 * 6].start;
    let clock = world.devices[0].clock;
    let nominal =
        MILLISECOND + 9599 * 1500 * MILLISECOND * 1_000_000_000 / (1_000_000_000 + clock.ppb);
    assert!(
        (last - nominal).abs() < 1000 * UNIT,
        "{}",
        (last - nominal) / UNIT
    );
}

#[test]
fn rounds_can_be_minutes_apart() {
    // 100 blocks of 3 s make 5 minutes, in which the clocks wrap 17 times.
    let params = Params {
        block_ms: 3000,
        block_stride: 99,
        ..round_params()
    };
    let mut world = Setup {
        params,
        ..Setup::default()
    }
    .start();
    let mut count = 0;
    world.loss = Box::new(move |frame| {
        count += usize::from(is_control(frame));
        is_control(frame) && (count == 5 || (10..17).contains(&count))
    });
    // The controller's clock is fast, so stop a little earlier.
    world.run_until(300 * 25 * SECOND - SECOND);
    let mut expected = blocks(0, 300, 100);
    expected.extend(blocks(500, 800, 100));
    expected.extend(blocks(1600, 2400, 100));
    assert_eq!(world.measured(0), expected);
    assert_eq!(world.measured(1), expected);
    assert!(world.devices[1].searches > 0);

    // One block of an hour.
    let params = Params {
        block_ms: 3_600_000,
        ..round_params()
    };
    let mut world = Setup {
        params,
        joins: 1800 * SECOND,
        ..Setup::default()
    }
    .start();
    world.run_until(5 * 3600 * SECOND - SECOND);
    assert_eq!(world.measured(1), blocks(1, 4, 1));
}

#[test]
fn a_session_works_without_result_report_and_with_other_slots() {
    let params = Params {
        result_report: false,
        slots_per_round: 5,
        slot_rstu: 60_000,
        block_ms: 270,
        ..round_params()
    };
    let mut world = Setup {
        params,
        ..Setup::default()
    }
    .start();
    world.run_until(27 * SECOND);
    assert_eq!(world.measured(1), blocks(0, 99, 1));
    let reports = &world.devices[0].reports;
    assert_eq!(reports.len(), 100);
    assert!(
        reports
            .iter()
            .all(|report| report.result == Ok(RangingResult::default()))
    );
}

/// A controller that hops is out of scope, but its rounds can be found.
#[test]
fn a_hopping_controller_is_followed_by_searching() {
    let session = Session::new(round_params()).unwrap();
    let mut controlee = Controlee::new(session.clone(), None);
    let slot = 2 * 63_897_600;
    for (block, number) in [(3_u32, 0_u32), (4, 2), (5, 1)] {
        assert!(matches!(controlee.step(), Step::Search { .. }), "{block}");
        let slots = u64::from(block * 100 + number * 30);
        let at = |number: u64| {
            let start = 5_000_000_000 + (slots + number) * slot;
            FrameStart(Instant::from_rctu(start)).rmarker()
        };
        let index = session.index(Round { block, number }, 0);
        let received = |number, frame| Outcome::Received {
            at: at(number),
            frame,
        };

        let frame = standard_control(index);
        assert_eq!(controlee.report(received(0, &frame)), None);
        controlee.report(Outcome::ReceivedSts { at: at(1) });
        controlee.report(Outcome::Sent { at: at(2) });
        controlee.report(Outcome::ReceivedSts { at: at(3) });
        let frame = report_with_body(index + 4, "07 0200 00000008 7856 00000008");
        let report = controlee.report(received(4, &frame)).unwrap();
        assert_eq!(report.block, block);
        assert!(report.result.is_ok(), "{report:?}");
        assert!(matches!(controlee.step(), Step::Send { .. }));
        controlee.report(Outcome::Sent { at: at(5) });
    }
}

#[test]
fn the_controller_stops_before_the_index_wraps() {
    // 2^29 slots per block, so there is room for only a few of them.
    let params = Params {
        slot_rstu: 12,
        block_ms: 5_368_710,
        ..round_params()
    };
    let mut session = Session::new(params).unwrap();
    let start = FrameStart(Instant::from_rctu(0));
    let mut controller = Controller::new(session.clone(), Limits::default(), start);
    let mut controls = 0;
    let end = loop {
        match controller.step() {
            Step::Finished(end) => break end,
            Step::Wait { .. } => {
                controller.report(Outcome::Waited);
            }
            Step::Send { frame, at } => {
                controls += 1;
                let control = session.read_control(&frame).unwrap();
                assert_eq!(control.round.block(), controls - 1);
                if session.has_index(controls) {
                    // The round fails, and the next one comes.
                    controller.report(Outcome::Nothing);
                } else {
                    assert_eq!(control.action, crate::message::Action::Stop);
                    controller.report(Outcome::Sent { at });
                }
            }
            step => panic!("{step:?}"),
        }
    };
    assert_eq!(end, End::IndexUsedUp);
    assert!(controls >= 3, "{controls}");
}

/// Outcomes that no radio would give, at any time.
#[test]
fn no_outcome_panics() {
    let mut random = Random(0xfeed_beef_dead_c0de);
    let extreme = Params {
        slot_rstu: u16::MAX,
        block_ms: u32::MAX,
        slots_per_round: 70,
        block_stride: 255,
        ..round_params()
    };
    let short = Params {
        slot_rstu: 1,
        block_ms: 1,
        ..round_params()
    };
    for params in [round_params(), extreme, short] {
        for run in 0..30 {
            let session = Session::new(params).unwrap();
            let limits = if run % 3 == 0 {
                limits(50, 50)
            } else {
                limits(0, 0)
            };
            let start = FrameStart(Instant::from_rctu(random.next() << 8));
            let mut machines = [
                Machine::Controller(Controller::new(session.clone(), limits, start)),
                Machine::Controlee(Controlee::new(session.clone(), limits.failed_rounds)),
            ];
            let mut frame = vec![];
            for _ in 0..400 {
                for machine in &mut machines {
                    let step = machine.step();
                    if let Step::Send { frame: sent, .. } = &step {
                        frame = sent.to_vec();
                    }
                    if random.next().is_multiple_of(20) {
                        frame = random.bytes(200);
                    }
                    let mut at = Rmarker(Instant::from_rctu(random.next() << 8));
                    // Half of the time, what fits the step, to get further.
                    let fits = random.next().is_multiple_of(2);
                    let kind = match step {
                        Step::Send { at: planned, .. } | Step::SendSts { at: planned, .. }
                            if fits =>
                        {
                            at = planned;
                            0
                        }
                        Step::Receive { window } if fits => {
                            at = FrameStart(window.open).rmarker();
                            1
                        }
                        Step::ReceiveSts { window, .. } if fits => {
                            at = FrameStart(window.open).rmarker();
                            2
                        }
                        Step::Search { .. } if fits => 1,
                        Step::Wait { .. } if fits => 6,
                        _ => random.next() % 7,
                    };
                    machine.report(match kind {
                        0 => Outcome::Sent { at },
                        1 => Outcome::Received { at, frame: &frame },
                        2 => Outcome::ReceivedSts { at },
                        3 => Outcome::Nothing,
                        4 => Outcome::Damaged,
                        5 => Outcome::TooLate,
                        _ => Outcome::Waited,
                    });
                    if random.next().is_multiple_of(500)
                        && let Machine::Controller(controller) = machine
                    {
                        controller.stop();
                    }
                }
            }
        }
    }
}

#[test]
fn an_outcome_that_does_not_fit_fails_the_round() {
    let session = Session::new(round_params()).unwrap();
    let start = FrameStart(Instant::from_rctu(7));
    let mut controller = Controller::new(session, Limits::default(), start);
    // Before any step was taken there is nothing to report.
    assert_eq!(controller.report(Outcome::Nothing), None);
    let first = controller.step();
    let report = controller.report(Outcome::Waited).unwrap();
    assert_eq!(report.block, 0);
    let wrong = failure(Message::Control, Cause::WrongOutcome);
    assert_eq!(report.result, Err(wrong));
    assert_ne!(controller.step(), first);
}
