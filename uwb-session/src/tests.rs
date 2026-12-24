//! Tests of whole frames. The vectors are those of section 11 of PROTOCOL.md.

extern crate std;

use core::cell::Cell;
use std::format;
use std::vec::Vec;

use aes::cipher::BlockCipherEncrypt;
use ccm::aead::AeadInOut;
use ccm::consts::{U8, U13};
use ccm::{Ccm, KeyInit};

use crate::message::{Action, Control, Report};
use crate::ranging::{Intervals, time_of_flight};
use crate::*;

/// The payload keys of [`vector_params`] and [`round_params`].
const VECTOR_KEY: &str = "a5 5f ab 83 b6 20 f9 f6 a4 7c db 72 91 7c 73 8a";
const ROUND_KEY: &str = "3d b8 ad a7 b6 99 83 d0 05 6a 54 f4 53 66 b5 74";

const CONTROL_HEADER: &str =
    "49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08 08 08 ef cd ab 89 3c 1a 96 14 00 3f";
const REPORT_HEADER: &str =
    "49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08 08 08 ef cd ab 89 40 1a 96 14 00 3f";
const RESULT_HEADER: &str =
    "49 2b 34 12 26 13 00 ff 18 5a 08 08 08 08 08 08 08 08 ef cd ab 89 41 1a 96 14 00 3f";

const CONTROL_FRAME: &str = "
    49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
    08 08 ef cd ab 89 3c 1a 96 14 00 3f 37 f9 ec 42
    f1 64 1c c2 73 96 53 1f db 99 33 89 ab ab d6 b3
    18 63 c2 bb 8f f5 c7 6f 98 b4 42 72 e7 fb ca f5
    0d 5a 5e";
const REPORT_FRAME: &str = "
    49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
    08 08 ef cd ab 89 40 1a 96 14 00 3f 68 57 37 9c
    1c a4 20 65 f0 fd e4 f9 a8 6d c0 40 26 a2 ea d9
    18 02 67 cf f1 03 59 f3 be";
const RESULT_FRAME: &str = "
    49 2b 34 12 26 13 00 ff 18 5a 08 08 08 08 08 08
    08 08 ef cd ab 89 41 1a 96 14 00 3f d5 1f 2f b8
    3e 67 89 3a 06 c2 e0 62 91 d6 cd 54 51 fe ab 35
    bf";
const STOP_FRAME: &str = "
    49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
    08 08 ef cd ab 89 3c 1a 96 14 00 3f 27 f9 ec 42
    f1 64 18 c2 73 95 cb 97 fb 64 12 02 3a 8d 1e 07
    28 48 3b";

const CONTROLLER_TIMES: Intervals = Intervals {
    round_trip: 127_796_480,
    reply: 127_793_920,
};
const CONTROLEE_TIMES: Intervals = Intervals {
    round_trip: 127_795_200,
    reply: 127_795_200,
};

pub(crate) fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16).unwrap() as u8)
        .collect();
    assert_eq!(digits.len() % 2, 0);
    digits.chunks(2).map(|d| d[0] << 4 | d[1]).collect()
}

/// Section 11.1.
pub(crate) fn vector_params() -> Params {
    Params {
        v_upper: VUpper([0, 1, 2, 3, 4, 5, 6, 7]),
        ..Params::new(
            0x0123_4567,
            Channel::Ch9,
            PreambleCode::Code10,
            Addresses {
                controller: 0xaaa1,
                controlee: 0xaaa2,
            },
        )
    }
}

/// Section 11.3.
pub(crate) fn round_params() -> Params {
    Params {
        v_upper: VUpper([0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17]),
        ..Params::new(
            0x89ab_cdef,
            Channel::Ch9,
            PreambleCode::Code10,
            Addresses {
                controller: 0x1234,
                controlee: 0x5678,
            },
        )
    }
}

fn round_session() -> Session {
    Session::new(round_params()).unwrap()
}

/// Checks the FCS as the radio would, and removes it.
fn without_fcs(frame: &str) -> Vec<u8> {
    let mut frame = hex(frame);
    let fcs = frame.split_off(frame.len() - 2);
    let mut crc = 0_u16;
    for byte in &frame {
        crc ^= u16::from(*byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ if crc & 1 != 0 { 0x8408 } else { 0 };
        }
    }
    assert_eq!(fcs, crc.to_le_bytes());
    frame
}

/// Makes an authentic frame from any header and payload.
fn seal(key: &str, sender: u16, slot: u8, header: &[u8], payload: &[u8]) -> Vec<u8> {
    let key: [u8; 16] = hex(key).try_into().unwrap();
    let [s0, s1] = sender.to_be_bytes();
    let nonce = [0, 0, 0, 0, 0, 0, s0, s1, 0, 0, 0, slot, 6];
    let mut encrypted = payload.to_vec();
    let tag = Ccm::<aes::Aes128, U8, U13>::new(&key.into())
        .encrypt_inout_detached(&nonce.into(), header, encrypted.as_mut_slice().into())
        .unwrap();
    [header, &encrypted, &tag].concat()
}

fn control_payload(entries: &[u32]) -> Vec<u8> {
    let mut payload = (0x9000 + 7 + 4 * entries.len() as u16)
        .to_le_bytes()
        .to_vec();
    payload.extend([0xff, 0x18, 0x5a, 3, entries.len() as u8, 0, 0]);
    payload.extend(entries.iter().flat_map(|entry| entry.to_le_bytes()));
    payload
}

fn read_control_payload(payload: &[u8]) -> Result<Control, ReadError> {
    let frame = seal(ROUND_KEY, 0x1234, 0, &hex(CONTROL_HEADER), payload);
    round_session().read_control(&frame)
}

fn read_entries(entries: &[u32]) -> Result<Action, ReadError> {
    read_control_payload(&control_payload(entries)).map(|control| control.action)
}

/// An authentic control message with the usual slots, for [`round_params`].
pub(crate) fn standard_control(index: u32) -> Vec<u8> {
    let mut header = hex(CONTROL_HEADER);
    header[22..26].copy_from_slice(&index.to_le_bytes());
    let payload = control_payload(&standard_entries());
    seal(ROUND_KEY, 0x1234, 0, &header, &payload)
}

/// An authentic measurement report in slot 4 with this body, after the message type.
pub(crate) fn report_with_body(index: u32, body: &str) -> Vec<u8> {
    let mut header = hex(REPORT_HEADER);
    header[22..26].copy_from_slice(&index.to_le_bytes());
    seal(ROUND_KEY, 0x1234, 4, &header, &payload(4, body))
}

/// Reads a measurement report with this body, after the message type.
fn read_report_body(body: &str) -> Result<Report, ReadError> {
    let frame = seal(ROUND_KEY, 0x1234, 4, &hex(REPORT_HEADER), &payload(4, body));
    let mut session = round_session();
    session.read_report(&session.schedule(5), &frame)
}

fn read_result_body(body: &str) -> Result<RangingResult, ReadError> {
    let frame = seal(ROUND_KEY, 0x5678, 5, &hex(RESULT_HEADER), &payload(5, body));
    let mut session = round_session();
    session.read_result(&session.schedule(5), 5, &frame)
}

fn payload(kind: u8, body: &str) -> Vec<u8> {
    let body = hex(body);
    let mut payload = (0x9004 + body.len() as u16).to_le_bytes().to_vec();
    payload.extend([0xff, 0x18, 0x5a, kind]);
    payload.extend(body);
    payload
}

fn entry(role: u32, slot: u32, address: u32, kind: u32) -> u32 {
    role | slot << 1 | address << 9 | kind << 25
}

const STOP: u32 = 1 << 29;

fn standard_entries() -> [u32; 5] {
    [
        entry(1, 1, 0x1234, 0),
        entry(0, 2, 0x5678, 1),
        entry(1, 3, 0x1234, 2),
        entry(1, 4, 0x1234, 4),
        entry(0, 5, 0x5678, 5),
    ]
}

/// Bytes that look random, but are the same in every run.
pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32
    }

    pub(crate) fn bytes(&mut self, max: u64) -> Vec<u8> {
        let length = self.next() % (max + 1);
        (0..length).map(|_| self.next() as u8).collect()
    }
}

/// Like hardware: it keeps nothing, and cannot be copied.
struct CountingAes<'a> {
    blocks: &'a Cell<u32>,
    /// How often the key was another one than before.
    keys: &'a Cell<u32>,
    key: [u8; 16],
}

impl Aes128 for CountingAes<'_> {
    fn encrypt(&mut self, key: &[u8; 16], block: &mut [u8; 16]) {
        self.blocks.set(self.blocks.get() + 1);
        if *key != self.key {
            self.key = *key;
            self.keys.set(self.keys.get() + 1);
        }
        ::aes::Aes128::new(key.into()).encrypt_block(block.into());
    }
}

/// How long a message takes depends on this, and there is little time in a round.
#[test]
fn messages_take_few_blocks() {
    let (blocks, keys) = (Cell::new(0), Cell::new(0));
    let aes = || CountingAes {
        blocks: &blocks,
        keys: &keys,
        key: [0; 16],
    };
    let mut mine = aes();
    let session = Session::with_aes(round_params(), &mut mine).unwrap();
    assert_eq!((blocks.take(), keys.take()), (18, 2));
    let start = FrameStart(Instant::from_rctu(0));
    let mut controller = Controller::new(session, Limits::default(), start);
    let session = Session::with_aes(round_params(), aes()).unwrap();
    let mut controlee = Controlee::new(session, None);
    blocks.set(0);
    keys.set(0);

    let rmarker = |slot: u64| Rmarker(Instant::from_rctu(slot * 127_795_200 + 5_000_000));
    let mut data;
    let mut used = Vec::new();
    for slot in 0..6 {
        let from_controller = !matches!(slot, 2 | 5);
        let (sent, heard) = if from_controller {
            (controller.step(), controlee.step())
        } else {
            (controlee.step(), controller.step())
        };
        let written = blocks.take();
        let at = rmarker(slot);
        let received = match (&sent, &heard) {
            (Step::SendSts { .. }, Step::ReceiveSts { .. }) => Outcome::ReceivedSts { at },
            (Step::Send { frame, .. }, Step::Receive { .. } | Step::Search { .. }) => {
                data = frame.to_vec();
                Outcome::Received { at, frame: &data }
            }
            steps => panic!("{steps:?}"),
        };
        let reports = if from_controller {
            [
                controller.report(Outcome::Sent { at }),
                controlee.report(received),
            ]
        } else {
            [
                controlee.report(Outcome::Sent { at }),
                controller.report(received),
            ]
        };
        for report in reports.into_iter().flatten() {
            assert!(report.result.is_ok(), "{report:?}");
        }
        used.push((written, blocks.take()));
    }
    assert_eq!(used, [(8, 8), (0, 0), (0, 0), (0, 0), (8, 8), (6, 6)]);
    // Each loads the payload key once.
    assert_eq!(keys.get(), 2);
}

/// Gives the bytes to every reader.
fn read_all(session: &mut Session, frame: &[u8]) -> [Option<ReadError>; 3] {
    let schedule = session.schedule(5);
    [
        session.read_control(frame).err(),
        session.read_report(&schedule, frame).err(),
        session.read_result(&schedule, 5, frame).err(),
    ]
}

#[test]
fn control_message_matches_the_vector() {
    let mut session = Session::new(vector_params()).unwrap();
    let header =
        hex("49 2b a2 aa 26 13 00 ff 18 5a 08 08 08 08 08 08 08 08 67 45 23 01 78 be 9b 0b 00 3f");
    let payload = hex(
        "1b 90 ff 18 5a 03 05 00 00 03 42 55 01 04 44 55 03 07 42 55 05 09 42 55 09 0a 44 55 0b",
    );
    let frame = [
        header.clone(),
        hex(
            "cb a4 fd 37 d1 99 44 88 7c 2b ec 2e 1a 99 8e 80 61 7c 44 b5 e8 e3 f3 35 3a b9 f2 29 1b",
        ),
        hex("80 4b ba e1 a9 2a 20 28"),
    ]
    .concat();
    assert_eq!(seal(VECTOR_KEY, 0xaaa1, 0, &header, &payload), frame);

    let schedule = session.schedule(0);
    assert_eq!(session.write_control(&schedule)[..], frame);
    let control = session.read_control(&frame).unwrap();
    assert_eq!(control.stride, 0);
    assert_eq!(control.round, schedule.round());
    assert_eq!(control.action, Action::Range(schedule));

    let sts = session.sts(0);
    assert_eq!(
        sts.v.to_be_bytes()[..],
        hex("00 01 02 03 04 05 06 07 00 00 00 00 17 27 41 19")
    );
    assert_eq!(
        sts.key[..],
        hex("dd 98 97 f2 b8 5c 9d c8 a7 de c0 1c ca 5b 61 db")
    );
}

#[test]
fn a_whole_round_matches_the_vectors() {
    let mut controller = round_session();
    let mut controlee = round_session();

    let schedule = controller.schedule(5);
    let round = schedule.round();
    assert_eq!((round.block(), round.number()), (5, 0));
    assert_eq!(controller.index(round, 0), 0x1496_1a3c);
    assert_eq!(controller.index(round, 4), 0x1496_1a40);
    assert_eq!(controller.index(round, 5), 0x1496_1a41);

    let frame = controller.write_control(&schedule);
    assert_eq!(frame[..], without_fcs(CONTROL_FRAME));
    let control = controlee.read_control(&frame).unwrap();
    assert_eq!(control.round, round);
    assert_eq!(control.stride, 0);
    let Action::Range(received) = control.action else {
        panic!("{control:?}");
    };
    assert_eq!(received, schedule);
    assert_eq!(received.initiation_slot(), 1);
    assert_eq!(received.response_slot(), 2);
    assert_eq!(received.final_slot(), 3);
    assert_eq!(received.report_slot(), 4);
    assert_eq!(received.result_slot(), Some(5));

    for (slot, v) in [
        (1, "10 11 12 13 14 15 16 17 00 00 00 01 36 33 e9 42"),
        (2, "10 11 12 13 14 15 16 17 00 00 00 02 36 33 e9 42"),
        (3, "10 11 12 13 14 15 16 17 00 00 00 03 36 33 e9 42"),
    ] {
        assert_eq!(controller.sts(slot).v.to_be_bytes()[..], hex(v));
        assert_eq!(controller.sts(slot), controlee.sts(slot));
    }

    let frame = controller.write_report(&schedule, CONTROLLER_TIMES);
    assert_eq!(frame[..], without_fcs(REPORT_FRAME));
    let report = controlee.read_report(&received, &frame).unwrap();
    assert_eq!(report.controller, CONTROLLER_TIMES);
    assert!(!report.hopping);

    let time = time_of_flight(report.controller, CONTROLEE_TIMES);
    assert_eq!(time.rctu(), 640);
    let frame = controlee.write_result(&received, 5, time);
    assert_eq!(frame[..], without_fcs(RESULT_FRAME));
    let result = controller.read_result(&schedule, 5, &frame).unwrap();
    assert_eq!(result.time_of_flight, Some(time));
    assert_eq!((result.azimuth, result.elevation), (None, None));

    let frame = controller.write_stop(5);
    assert_eq!(frame[..], without_fcs(STOP_FRAME));
    let control = controlee.read_control(&frame).unwrap();
    assert_eq!(control.round, round);
    assert_eq!(control.action, Action::Stop);
}

#[test]
fn result_report_and_stride_are_the_controllers_choice() {
    let mut controller = Session::new(Params {
        block_stride: 255,
        result_report: false,
        slots_per_round: 5,
        ..round_params()
    })
    .unwrap();
    let schedule = controller.schedule(7);
    assert_eq!(schedule.result_slot(), None);

    let frame = controller.write_control(&schedule);
    let control = round_session().read_control(&frame).unwrap();
    assert_eq!(control.stride, 255);
    assert_eq!(control.action, Action::Range(schedule));

    let control = round_session()
        .read_control(&controller.write_stop(7))
        .unwrap();
    assert_eq!(control.stride, 255);
    assert_eq!(control.action, Action::Stop);
}

#[test]
fn a_negative_result_is_sent_as_zero() {
    let mut session = round_session();
    let schedule = session.schedule(5);
    for (sent, received) in [(0, 0), (-3, 0), (i32::MAX, i32::MAX)] {
        let frame = session.write_result(&schedule, 5, TimeOfFlight::from_rctu(sent));
        let result = session.read_result(&schedule, 5, &frame).unwrap();
        let received = TimeOfFlight::from_rctu(received);
        assert_eq!(result.time_of_flight, Some(received));
    }
}

#[test]
fn changed_frames_are_refused() {
    let mut session = round_session();
    let schedule = session.schedule(5);
    type Read<'a> = &'a dyn Fn(&mut Session, &[u8]) -> Option<ReadError>;
    let read: [(&str, Read); 4] = [
        (CONTROL_FRAME, &|s, f| s.read_control(f).err()),
        (STOP_FRAME, &|s, f| s.read_control(f).err()),
        (REPORT_FRAME, &|s, f| s.read_report(&schedule, f).err()),
        (RESULT_FRAME, &|s, f| s.read_result(&schedule, 5, f).err()),
    ];
    for (frame, read) in read {
        let mut read = |frame: &[u8]| read(&mut session, frame);
        let good = without_fcs(frame);
        assert_eq!(read(&good), None);
        for at in 0..good.len() {
            for change in (0..8).map(|bit| 1 << bit).chain([0xff]) {
                let mut frame = good.clone();
                frame[at] ^= change;
                assert!(read(&frame).is_some(), "byte {at} ^ {change:#x}");
            }
        }
        for length in 0..good.len() {
            assert!(read(&good[..length]).is_some(), "{length} bytes");
        }
        let longer = [&good[..], &[0]].concat();
        assert_eq!(read(&longer), Some(ReadError::NotAuthentic));
    }

    // The block is known from the index only, so a wrong one must not get out.
    let mut frame = without_fcs(CONTROL_FRAME);
    frame[22] ^= 1;
    assert_eq!(session.read_control(&frame), Err(ReadError::NotAuthentic));
}

#[test]
fn frames_of_others_are_refused() {
    let mut session = round_session();
    let schedule = session.schedule(5);
    let control = without_fcs(CONTROL_FRAME);
    let report = without_fcs(REPORT_FRAME);

    assert_eq!(
        session.read_report(&session.schedule(6), &report),
        Err(ReadError::WrongIndex)
    );
    assert_eq!(
        session.read_result(&schedule, 5, &report),
        Err(ReadError::WrongAddress)
    );
    // The slot is part of the nonce.
    assert_eq!(session.read_control(&report), Err(ReadError::NotAuthentic));

    let mut params = round_params();
    params.session_id += 1;
    let mut other = Session::new(params).unwrap();
    assert_eq!(other.read_control(&control), Err(ReadError::WrongSession));
    let mut params = round_params();
    params.addresses.controlee += 1;
    let mut other = Session::new(params).unwrap();
    assert_eq!(other.read_control(&control), Err(ReadError::WrongAddress));
    let mut params = round_params();
    params.addresses.controller += 1;
    let mut other = Session::new(params).unwrap();
    assert_eq!(other.read_control(&control), Err(ReadError::NotAuthentic));
    let mut params = round_params();
    params.preamble_code = PreambleCode::Code9;
    let mut other = Session::new(params).unwrap();
    assert_eq!(other.read_control(&control), Err(ReadError::NotAuthentic));

    let mut header = hex(CONTROL_HEADER);
    header[2..4].fill(0xff);
    let payload = control_payload(&standard_entries());
    let broadcast = seal(ROUND_KEY, 0x1234, 0, &header, &payload);
    let control = session.read_control(&broadcast).unwrap();
    assert_eq!(control.action, Action::Range(schedule));
}

/// Section 10.1, steps 2 to 5.
#[test]
fn headers_follow_the_rules() {
    let ours = hex("13 00 ff 18 5a 08 08 08 08 08 08 08 08 ef cd ab 89 3c 1a 96 14");
    let other_padding = hex("13 00 ff 18 5a 01 02 03 04 05 06 07 00 ef cd ab 89 3c 1a 96 14");
    let short = hex("12 00 ff 18 5a 08 08 08 08 08 08 08 ef cd ab 89 3c 1a 96 14");
    let long = hex("14 00 ff 18 5a 08 08 08 08 08 08 08 08 08 ef cd ab 89 3c 1a 96 14");
    let other_vendor = hex("04 00 01 02 03 04");
    let tiny_vendor = hex("01 00 ff");
    let other_id = hex("83 00 ff 18 5a");
    let payload_ie = hex("00 80");
    let end = hex("00 3f");
    let long_end = hex("01 3f 00");

    let read = |start: &str, ies: &[&[u8]]| {
        let header = [&hex(start)[..], &ies.concat()].concat();
        let payload = control_payload(&standard_entries());
        round_session()
            .read_control(&seal(ROUND_KEY, 0x1234, 0, &header, &payload))
            .err()
    };
    let start = "49 2b 78 56 26";
    let refused = Some(ReadError::NotAFrame);
    assert_eq!(read(start, &[&ours, &end]), None);
    assert_eq!(read(start, &[&other_padding, &end]), None);
    assert_eq!(read(start, &[&other_vendor, &ours, &end]), None);
    let all = [&tiny_vendor[..], &other_id, &ours, &other_vendor, &end];
    assert_eq!(read(start, &all), None);

    assert_eq!(read(start, &[&end]), refused);
    assert_eq!(read(start, &[&other_vendor, &end]), refused);
    assert_eq!(read(start, &[&ours, &ours, &end]), refused);
    assert_eq!(read(start, &[&short, &end]), refused);
    assert_eq!(read(start, &[&long, &end]), refused);
    assert_eq!(read(start, &[&payload_ie, &ours, &end]), refused);
    assert_eq!(read(start, &[&ours, &long_end]), refused);
    assert_eq!(read("49 2a 78 56 26", &[&ours, &end]), refused);
    assert_eq!(read("69 2b 78 56 26", &[&ours, &end]), refused);
    assert_eq!(read("49 2b 78 56 25", &[&ours, &end]), refused);
    assert_eq!(read("49 2b 78 56 06", &[&ours, &end]), refused);
    // The longest frame has 125 bytes without the FCS. The first one has just that.
    let longest = other_vendor.repeat(10);
    assert_eq!(read(start, &[&longest, &ours, &end]), None);
    let too_long = other_vendor.repeat(11);
    assert_eq!(read(start, &[&too_long, &ours, &end]), refused);
}

#[test]
fn the_index_gives_the_round() {
    let session = round_session();
    let initial = 0x1496_1848_u32;
    let after = |block| session.index(session.schedule(block).round(), 0);
    let mut session = session.clone();
    let mut read = |index: u32| {
        let control = session.read_control(&standard_control(index))?;
        assert_eq!(session.index(control.round, 0), index);
        Ok((control.round.block(), control.round.number()))
    };
    assert_eq!(read(initial), Ok((0, 0)));
    // Without hopping it is always round 0, but another one does no harm.
    assert_eq!(read(initial + 60), Ok((0, 2)));
    assert_eq!(read(initial + 230), Ok((2, 1)));

    let wrong = Err(ReadError::WrongIndex);
    // Not the first slot of a round.
    assert_eq!(read(initial + 1), wrong);
    // The 10 slots at the end of the block are not a round.
    assert_eq!(read(initial + 90), wrong);

    // The index wraps, but the block goes on.
    let last = (u32::MAX - initial) / 100;
    assert_eq!(read(initial + last * 100), Ok((last, 0)));
    let index = after(last + 1);
    assert!(index < initial);
    assert_eq!(read(index), Ok((last + 1, 0)));
    assert_eq!(read(index + 30), Ok((last + 1, 1)));
    assert_eq!(read(index + 1), wrong);
    // The slot before the session is slot 95 of a block.
    assert_eq!(read(initial - 1), wrong);
}

/// Section 7.1.
#[test]
fn control_messages_follow_the_rules() {
    let bad = Err(ReadError::BadMessage);
    let mine = 0x5678;
    let other = 0x9abc;
    let standard = standard_entries();
    let expected = Ok(Action::Range(round_session().schedule(5)));
    assert_eq!(read_entries(&standard), expected);

    // Rule 1: long enough. Longer is fine.
    let good = control_payload(&standard);
    let mut long = good.clone();
    long[0] += 2;
    long.extend([1, 2]);
    assert_eq!(read_control_payload(&long).map(|c| c.action), expected);
    let mut short = good.clone();
    short[0] -= 1;
    short.pop();
    assert_eq!(
        read_control_payload(&short).err(),
        Some(ReadError::BadMessage)
    );
    // The reserved byte, the reserved bits, and the upper half of the message type.
    let mut reserved = good.clone();
    reserved[7] = 0xff;
    reserved[5] |= 0xf0;
    reserved[12] |= 0xc0;
    assert_eq!(read_control_payload(&reserved).map(|c| c.action), expected);

    // Rule 2: stop entries, also with other bits set.
    assert_eq!(read_entries(&[STOP | mine << 9]), Ok(Action::Stop));
    assert_eq!(
        read_entries(&[STOP | entry(1, 200, mine, 9)]),
        Ok(Action::Stop)
    );
    assert_eq!(read_entries(&[STOP | other << 9]), Ok(Action::Wait));
    let with = |extra: &[u32]| read_entries(&[&standard[..], extra].concat());
    assert_eq!(with(&[STOP | other << 9]), expected);
    assert_eq!(with(&[STOP | mine << 9]), Ok(Action::Stop));

    // Rule 3: slots go up, and are in the round.
    assert_eq!(read_entries(&[entry(1, 0, 0x1234, 0)]), bad);
    assert_eq!(with(&[entry(0, 5, other, 5)]), bad);
    assert_eq!(with(&[entry(0, 4, other, 5)]), bad);
    assert_eq!(with(&[entry(0, 29, other, 5)]), expected);
    assert_eq!(with(&[entry(0, 30, other, 5)]), bad);

    // Rule 4: the controller does not have my address.
    assert_eq!(read_entries(&[entry(1, 1, mine, 0)]), bad);
    assert_eq!(read_entries(&[entry(1, 1, mine, 9)]), bad);

    // Rule 5: entries that are not for me.
    for kind in 7..16 {
        assert_eq!(with(&[entry(1, 6, 0x1234, kind)]), expected);
        assert_eq!(with(&[entry(0, 6, mine, kind)]), expected);
    }
    let several = [
        entry(1, 1, 0x1234, 0),
        entry(0, 2, other, 1),
        entry(0, 3, mine, 1),
        entry(1, 4, 0x1234, 2),
        entry(1, 6, 0x1234, 4),
        entry(0, 7, other, 5),
        entry(0, 9, mine, 5),
    ];
    let Ok(Action::Range(schedule)) = read_entries(&several) else {
        panic!();
    };
    assert_eq!(schedule.initiation_slot(), 1);
    assert_eq!(schedule.response_slot(), 3);
    assert_eq!(schedule.final_slot(), 4);
    assert_eq!(schedule.report_slot(), 6);
    assert_eq!(schedule.result_slot(), Some(9));

    // Rule 6: types go up.
    let twice = [entry(1, 1, 0x1234, 0), entry(1, 2, 0x1234, 0)];
    assert_eq!(read_entries(&twice), bad);
    let swapped = [entry(1, 1, 0x1234, 2), entry(0, 2, mine, 1)];
    assert_eq!(read_entries(&swapped), bad);

    // Rule 7: an error counts, whatever else there is.
    assert_eq!(
        read_entries(&[STOP | mine << 9, entry(1, 0, 0x1234, 0)]),
        bad
    );

    // Not in the rules: the wrong sender, a second control message, and an update.
    assert_eq!(read_entries(&[entry(0, 1, mine, 0)]), bad);
    assert_eq!(read_entries(&[entry(1, 1, 0x1234, 1)]), bad);
    assert_eq!(read_entries(&[entry(1, 1, 0x1234, 3)]), bad);
    assert_eq!(with(&[entry(1, 6, 0x1234, 6)]), expected);
    assert_eq!(with(&[entry(0, 6, mine, 6)]), expected);
    assert_eq!(with(&[entry(0, 6, other, 6)]), expected);
    // Updates come last, at most one from each side, and six entries are the limit.
    let updates = [entry(1, 5, 0x1234, 6), entry(0, 6, mine, 6)];
    let with_updates = |updates: &[u32]| read_entries(&[&standard[..4], updates].concat());
    assert!(matches!(with_updates(&updates), Ok(Action::Range(_))));
    let twice = [entry(1, 5, 0x1234, 6), entry(1, 6, 0x1234, 6)];
    assert_eq!(with_updates(&twice), bad);
    let early = [entry(1, 5, 0x1234, 6), entry(0, 6, mine, 5)];
    assert_eq!(with_updates(&early), bad);
    let many = [entry(1, 6, 0x1234, 6), entry(0, 7, mine, 6)];
    assert_eq!(with(&many), bad);

    // Not enough slots for ranging.
    assert_eq!(read_entries(&[]), Ok(Action::Wait));
    for missing in 0..4 {
        let mut entries = standard.to_vec();
        entries.remove(missing);
        assert_eq!(read_entries(&entries), Ok(Action::Wait));
    }
    let Ok(Action::Range(schedule)) = read_entries(&standard[..4]) else {
        panic!();
    };
    assert_eq!(schedule.result_slot(), None);
}

/// Section 10.1, step 7.
#[test]
fn payloads_follow_the_rules() {
    let good = control_payload(&standard_entries());
    let read = |ies: &[&[u8]]| read_control_payload(&ies.concat()).err();
    let other_vendor = hex("04 90 01 02 03 04");
    let tiny_vendor = hex("01 90 ff");
    let nested = hex("02 88 01 02");
    let end = hex("00 f8");
    let other_group = hex("03 a0 ff 18 5a");

    assert_eq!(read(&[&good]), None);
    assert_eq!(read(&[&good, &end]), None);
    assert_eq!(read(&[&good, &end, &[1]]), None);
    let all = [
        &tiny_vendor[..],
        &nested,
        &other_vendor,
        &good,
        &other_group,
    ];
    assert_eq!(read(&all), None);

    let bad = Some(ReadError::BadMessage);
    assert_eq!(read(&[&good, &good]), bad);
    assert_eq!(read(&[&good, &[0]]), bad);
    assert_eq!(read(&[&good, &hex("01 90")]), bad);
    assert_eq!(read(&[&good, &hex("00 10")]), bad);
    assert_eq!(read(&[&hex("03 90 ff 18 5a")]), bad);

    let wrong = Some(ReadError::WrongMessage);
    assert_eq!(read(&[]), wrong);
    assert_eq!(read(&[&other_vendor]), wrong);
    assert_eq!(read(&[&end, &good]), wrong);
    assert_eq!(read(&[&payload(4, "06 00 00")]), wrong);
}

/// Section 7.2.
#[test]
fn measurement_reports_follow_the_rules() {
    let times = |round_trip, reply| Intervals { round_trip, reply };
    let read = |body| read_report_body(body).map(|r| (r.controller, r.hopping));

    let expected = Ok((times(1000, 500), false));
    assert_eq!(read("06 0000 e8030000 7856 f4010000"), expected);
    assert_eq!(read("04 e8030000 7856 f4010000"), expected);
    // Bytes at the end.
    assert_eq!(read("04 e8030000 7856 f4010000 010203"), expected);
    // Hopping, with and without the next round.
    let hopping = Ok((times(1000, 500), true));
    assert_eq!(read("07 0200 e8030000 7856 f4010000"), hopping);
    assert_eq!(read("05 e8030000 7856 f4010000"), hopping);

    // The round trip is that of the first controlee: 1000 + 500 - 100.
    let several = "0e 0000 e8030000 bc9a f4010000 7856 64000000 0100 32000000";
    assert_eq!(read(several), Ok((times(1400, 100), false)));
    // It would be negative, or too large.
    let bad = Err(ReadError::BadMessage);
    assert_eq!(read("08 01000000 bc9a 02000000 7856 04000000"), bad);
    assert_eq!(read("08 ffffffff bc9a 02000000 7856 01000000"), bad);
    let largest = Ok((times(u32::MAX, u32::MAX), false));
    assert_eq!(read("04 ffffffff 7856 ffffffff"), largest);

    let missing = Err(ReadError::NotInReport);
    assert_eq!(read("04 e8030000 bc9a f4010000"), missing);
    assert_eq!(read("00 e8030000"), missing);
    for short in [
        "",
        "06",
        "06 00",
        "06 0000 e80300",
        "06 0000 e8030000 7856 f40100",
        "08 e8030000 7856 f4010000",
        "fc e8030000 7856 f4010000",
    ] {
        assert_eq!(read(short), bad, "{short}");
    }
}

/// Section 7.4.
#[test]
fn result_reports_follow_the_rules() {
    let time = |body| {
        let result = read_result_body(body).unwrap();
        result.time_of_flight.map(TimeOfFlight::rctu)
    };
    assert_eq!(time("00"), None);
    assert_eq!(time("01 80020000"), Some(640));
    assert_eq!(time("01 80020000 09"), Some(640));
    assert_eq!(time("e1 80020000"), Some(640));
    assert_eq!(time("01 ffffffff"), Some(0xffff_ffff));
    assert_eq!(time("11 00000000 05000000"), Some(-5));
    assert_eq!(time("11 00000000 ffffffff"), Some(-0xffff_ffff));
    // Both fields contradict each other, or one is missing.
    assert_eq!(time("11 07000000 05000000"), None);
    assert_eq!(time("10 05000000"), None);

    let result = read_result_body("1f 00000000 ff7f 11 0180 22 05000000").unwrap();
    assert_eq!(result.time_of_flight, Some(TimeOfFlight::from_rctu(-5)));
    let azimuth = result.azimuth.unwrap();
    assert!((azimuth.radians - core::f32::consts::PI).abs() < 1e-5);
    assert_eq!(azimuth.merit, Some(0x11));
    let elevation = result.elevation.unwrap();
    assert!((elevation.radians + core::f32::consts::FRAC_PI_2).abs() < 1e-5);
    assert_eq!(elevation.merit, Some(0x22));

    let result = read_result_body("04 0000").unwrap();
    assert_eq!((result.time_of_flight, result.azimuth), (None, None));
    let elevation = result.elevation.unwrap();
    assert_eq!((elevation.radians, elevation.merit), (0.0, None));

    for short in [
        "",
        "01 800200",
        "02 00",
        "0a 0000",
        "04 00",
        "0c 0000",
        "10 000000",
        "1f 00000000 ff7f 11 0180 22 050000",
    ] {
        assert_eq!(
            read_result_body(short),
            Err(ReadError::BadMessage),
            "{short}"
        );
    }
}

#[test]
fn no_input_panics() {
    let mut session = round_session();
    let mut random = Random(0x1234_5678_9abc_def1);
    for _ in 0..3_000 {
        // Nothing but noise, and noise after the start of a good frame.
        let noise = random.bytes(200);
        assert!(read_all(&mut session, &noise).iter().all(Option::is_some));
        for start in [CONTROL_HEADER, REPORT_HEADER, RESULT_HEADER] {
            let start = hex(start);
            let keep = random.next() as usize % (start.len() + 1);
            let frame = [&start[..keep], &noise].concat();
            assert!(read_all(&mut session, &frame).iter().all(Option::is_some));
        }

        // Authentic noise gets further. The results can be good or bad.
        let mut noise = random.bytes(89);
        for (kind, sender, slot, header) in [
            (3, 0x1234, 0, CONTROL_HEADER),
            (4, 0x1234, 4, REPORT_HEADER),
            (5, 0x5678, 5, RESULT_HEADER),
        ] {
            let header = hex(header);
            read_all(
                &mut session,
                &seal(ROUND_KEY, sender, slot, &header, &noise),
            );
            if noise.len() >= 6 {
                let length = 0x9000 + noise.len() as u16 - 2;
                noise[..2].copy_from_slice(&length.to_le_bytes());
                noise[2..6].copy_from_slice(&[0xff, 0x18, 0x5a, kind]);
                read_all(
                    &mut session,
                    &seal(ROUND_KEY, sender, slot, &header, &noise),
                );
            }
        }
    }
}

#[test]
fn time_of_flight_handles_any_times() {
    let times = |round_trip, reply| Intervals { round_trip, reply };
    let rctu = |a, b| time_of_flight(a, b).rctu();

    assert_eq!(rctu(CONTROLLER_TIMES, CONTROLEE_TIMES), 640);
    assert_eq!(rctu(CONTROLEE_TIMES, CONTROLLER_TIMES), 640);
    let metres = time_of_flight(CONTROLLER_TIMES, CONTROLEE_TIMES).metres();
    assert!((metres - 3.0018).abs() < 1e-4, "{metres}");

    // Rounded towards zero: ±7 / 8.
    assert_eq!(rctu(times(4, 1), times(2, 1)), 0);
    assert_eq!(rctu(times(1, 4), times(1, 2)), 0);
    // -(15 / 8).
    assert_eq!(rctu(times(1, 4), times(1, 4)), -1);

    let max = u32::MAX;
    assert_eq!(rctu(times(0, 0), times(0, 0)), 0);
    assert_eq!(rctu(times(max, max), times(max, max)), 0);
    assert_eq!(rctu(times(max, 0), times(max, 0)), i64::from(i32::MAX));
    assert_eq!(rctu(times(0, max), times(0, max)), -i64::from(i32::MAX));
    // The products are above 2^63, but the result is small.
    assert_eq!(rctu(times(max, max - 4), times(max, max - 4)), 2);

    let distance = TimeOfFlight::from_rctu(-640).metres();
    assert!((distance + 3.0018).abs() < 1e-4, "{distance}");
}

#[test]
fn intervals_come_from_a_40_bit_clock() {
    let marker = |rctu| Rmarker(Instant::from_rctu(rctu));
    let of_controller = |a, b, c| Intervals::of_controller(marker(a), marker(b), marker(c));
    let of_controlee = |a, b, c| Intervals::of_controlee(marker(a), marker(b), marker(c));
    let times = |round_trip, reply| Some(Intervals { round_trip, reply });

    assert_eq!(of_controller((1 << 40) - 10, 20, 50), times(30, 30));
    assert_eq!(of_controlee(100, 107, 120), times(13, 7));
    let max = u64::from(u32::MAX);
    assert_eq!(of_controller(5, 5 + max, 6 + max), times(u32::MAX, 1));
    assert_eq!(of_controller(5, 6 + max, 7 + max), None);
    assert_eq!(of_controlee(2, 1, 3), None);

    // Ranging marker and frame start are 73.27 µs apart, also when the clock wraps.
    let start = FrameStart(Instant::from_rctu((1 << 40) - 1));
    assert_eq!(start.rmarker(), marker(4_681_727));
    assert_eq!(start.rmarker().frame_start(), start);
}

#[test]
fn parameters_are_checked() {
    let check = |change: fn(&mut Params)| {
        let mut params = round_params();
        change(&mut params);
        Session::new(params).err()
    };
    assert_eq!(check(|_| ()), None);
    let error = Some(ParamsError::ZeroDuration);
    assert_eq!(check(|p| p.slot_rstu = 0), error);
    assert_eq!(check(|p| p.block_ms = 0), error);
    assert_eq!(
        check(|p| p.slots_per_round = 0),
        Some(ParamsError::RoundTooShort)
    );
    assert_eq!(
        check(|p| p.slots_per_round = 5),
        Some(ParamsError::RoundTooShort)
    );
    assert_eq!(check(|p| p.slots_per_round = 6), None);
    assert_eq!(check(|p| p.slots_per_round = 100), None);
    assert_eq!(
        check(|p| p.slots_per_round = 101),
        Some(ParamsError::RoundTooLong)
    );
    // 2048 slots of 2.5 ms are too long for the clock.
    assert_eq!(
        check(|p| (p.slot_rstu, p.block_ms, p.slots_per_round) = (3000, 60_000, 2048)),
        Some(ParamsError::RoundTooLong)
    );
    assert_eq!(
        check(|p| (p.slot_rstu, p.block_ms) = (1, u32::MAX)),
        Some(ParamsError::BlockTooLong)
    );
    assert_eq!(
        check(|p| p.addresses.controller = p.addresses.controlee),
        Some(ParamsError::Address)
    );
    assert_eq!(
        check(|p| p.addresses.controller = 0xffff),
        Some(ParamsError::Address)
    );
    assert_eq!(
        check(|p| p.addresses.controlee = 0xffff),
        Some(ParamsError::Address)
    );
}

#[test]
fn every_setting_in_the_digest_is_in_its_place() {
    let params = Params {
        channel: Channel::Ch5,
        preamble_code: PreambleCode::Code12,
        sfd: Sfd::Ieee802154a,
        // 2001 / 1.2 = 1667.5, rounded down.
        slot_rstu: 2001,
        ..round_params()
    };
    assert_eq!(
        params.digest_input()[..],
        hex("02 00 00 05 06 83 00 03 0c 00 00 01 03 89 ab cd ef")
    );
    let radio = params.radio_settings();
    assert_eq!(radio.channel, Channel::Ch5);
    assert_eq!(radio.preamble_code, PreambleCode::Code12);
    assert_eq!(radio.sfd, Sfd::Ieee802154a);
}

#[test]
fn debug_shows_no_secrets() {
    let session = round_session();
    let text = format!("{session:?}");
    assert!(text.ends_with("result_report: true }, .. }"), "{text}");
    assert!(text.contains("v_upper: VUpper(..)"), "{text}");
    assert_eq!(format!("{:?}", session.sts(1)), "Sts(..)");
}
