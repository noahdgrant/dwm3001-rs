//! Checks the header of addressed frames.

use dw3110::{BROADCAST, Header};

const HEADER: Header = Header {
    network: 0x1234,
    to: 0x5678,
    from: 0x9abc,
    sequence: 7,
};
const BYTES: [u8; 9] = [0x41, 0x88, 7, 0x34, 0x12, 0x78, 0x56, 0xbc, 0x9a];

#[test]
fn is_an_802_15_4_data_frame() {
    assert_eq!(HEADER.to_bytes(), BYTES);
    assert_eq!(Header::parse(&BYTES), Some((HEADER, &[][..])));
    let everyone = Header {
        to: BROADCAST,
        ..HEADER
    };
    assert_eq!(everyone.to_bytes()[5..7], [0xff, 0xff]);
}

#[test]
fn parse_allows_flags_that_do_not_change_the_layout() {
    let mut bytes = BYTES;
    bytes[0] |= 1 << 4 | 1 << 5;
    bytes[1] |= 1 << 4;
    assert_eq!(Header::parse(&bytes), Some((HEADER, &[][..])));
}

#[test]
fn parse_rejects_other_layouts() {
    assert_eq!(Header::parse(&[]), None);
    assert_eq!(Header::parse(&BYTES[..8]), None);
    // Another type, security, two networks, long addresses, no sequence number,
    // version 2.
    for (byte, bit) in [(0, 1), (0, 3), (0, 6), (1, 2), (1, 6), (1, 0), (1, 5)] {
        let mut bytes = BYTES;
        bytes[byte] ^= 1 << bit;
        assert_eq!(Header::parse(&bytes), None, "byte {byte}, bit {bit}");
    }
}
