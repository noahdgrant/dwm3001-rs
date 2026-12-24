//! Addresses, for several boards that share the air.

/// The address that every board of a network listens to.
pub const BROADCAST: u16 = 0xffff;

/// The address of a board: see [`Config::address`](crate::Config::address).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Address {
    /// The network (PAN ID). Boards that belong together have the same one. Do not
    /// use 0xffff, which stands for every network.
    pub network: u16,
    /// This board (short address), different for each one in the network. Do not
    /// use 0xffff, which is [`BROADCAST`], or 0xfffe, which stands for a board
    /// without an address.
    pub device: u16,
}

impl Address {
    /// PANADR.
    pub(crate) fn register(self) -> u32 {
        u32::from(self.network) << 16 | u32::from(self.device)
    }
}

/// The start of a frame that says who it is for. It is the header of an
/// IEEE 802.15.4 data frame with short addresses, in one network. For other frames,
/// see [`FrameHeader`].
///
/// ```
/// use dw3110::Header;
///
/// let header = Header { network: 0x1234, to: 2, from: 1, sequence: 0 };
/// let mut frame = [0; Header::LENGTH + 5];
/// frame[..Header::LENGTH].copy_from_slice(&header.to_bytes());
/// frame[Header::LENGTH..].copy_from_slice(b"hello");
///
/// assert_eq!(Header::parse(&frame), Some((header, &b"hello"[..])));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Header {
    /// The network of both boards.
    pub network: u16,
    /// The board that this is for, or [`BROADCAST`].
    pub to: u16,
    /// The board that sends this.
    pub from: u16,
    /// A number of your choice, usually one more for every frame.
    pub sequence: u8,
}

impl Header {
    /// The length in bytes.
    pub const LENGTH: usize = 9;

    /// A data frame, with short addresses that share one network.
    const FRAME_CONTROL: u16 = 1 | 1 << 6 | 2 << 10 | 2 << 14;
    /// What does not change the layout: whether more data follows, whether the
    /// sender wants an acknowledgement, and version 0 or 1.
    const IGNORED: u16 = 1 << 4 | 1 << 5 | 1 << 12;

    /// The bytes to start the payload with.
    pub fn to_bytes(self) -> [u8; Self::LENGTH] {
        let [c0, c1] = Self::FRAME_CONTROL.to_le_bytes();
        let [n0, n1] = self.network.to_le_bytes();
        let [t0, t1] = self.to.to_le_bytes();
        let [f0, f1] = self.from.to_le_bytes();
        [c0, c1, self.sequence, n0, n1, t0, t1, f0, f1]
    }

    /// Splits a payload into the header and what comes after it. `None` means that
    /// it starts with something else, such as another kind of 802.15.4 header.
    pub fn parse(payload: &[u8]) -> Option<(Self, &[u8])> {
        let (header, rest) = payload.split_first_chunk::<{ Self::LENGTH }>()?;
        let &[c0, c1, sequence, n0, n1, t0, t1, f0, f1] = header;
        if u16::from_le_bytes([c0, c1]) & !Self::IGNORED != Self::FRAME_CONTROL {
            return None;
        }
        let header = Self {
            network: u16::from_le_bytes([n0, n1]),
            to: u16::from_le_bytes([t0, t1]),
            from: u16::from_le_bytes([f0, f1]),
            sequence,
        };
        Some((header, rest))
    }
}

/// A kind of IEEE 802.15.4 frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum FrameType {
    /// Says that a network is there.
    Beacon = 0,
    /// Anything you like.
    Data = 1,
    /// Says that a frame came in.
    Ack = 2,
    /// A command of the 802.15.4 standard, such as a request to join.
    Command = 3,
    /// Not in use yet.
    Reserved = 4,
    /// A frame with a shorter header.
    Multipurpose = 5,
    /// A part of a longer frame.
    Fragment = 6,
    /// For other standards.
    Extended = 7,
}

impl FrameType {
    /// The bits of FF_CFG that let these through.
    pub(crate) fn filter(types: &[Self]) -> u16 {
        types.iter().fold(0, |bits, &kind| bits | 1 << kind as u16)
    }
}

/// A board, in a [`FrameHeader`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Device {
    /// A 16-bit address: [`Address::device`], or [`BROADCAST`].
    Short(u16),
    /// A 64-bit address: see [`Dw3110::set_long_address`](crate::Dw3110::set_long_address).
    Long(u64),
}

/// The header of an IEEE 802.15.4 beacon, data frame, acknowledgement or command, of
/// version 0 or 1. Use this if [`Header`] is not enough.
///
/// ```
/// use dw3110::{Device, FrameHeader};
///
/// let mut header = FrameHeader::data(0x1234, Device::Long(0x1122_3344_5566_7788), Device::Short(1));
/// header.sequence = 5;
///
/// let mut frame = [0; FrameHeader::MAX_LENGTH + 5];
/// let length = header.write_to(&mut frame);
/// frame[length..][..5].copy_from_slice(b"hello");
/// let frame = &frame[..length + 5];
///
/// assert_eq!(FrameHeader::parse(frame), Some((header, &b"hello"[..])));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct FrameHeader {
    /// The kind of frame.
    pub frame_type: FrameType,
    /// Whether the sender wants an acknowledgement.
    pub request_ack: bool,
    /// The network of both boards. It is not in the frame if there is no address, and
    /// then reads as 0xffff.
    pub network: u16,
    /// The board that this is for. Beacons and acknowledgements have none.
    pub to: Option<Device>,
    /// The board that sends this. Acknowledgements have none.
    pub from: Option<Device>,
    /// A number of your choice, usually one more for every frame. An acknowledgement
    /// has the number of the frame that it is for.
    pub sequence: u8,
}

impl FrameHeader {
    /// The length in bytes of the longest header.
    pub const MAX_LENGTH: usize = 21;

    const REQUEST_ACK: u16 = 1 << 5;
    /// Both boards are in the network that is in the frame.
    const ONE_NETWORK: u16 = 1 << 6;
    /// Whether more data follows, and version 0 or 1.
    const IGNORED: u16 = 1 << 4 | 1 << 12;

    /// The header of a data frame.
    pub const fn data(network: u16, to: Device, from: Device) -> Self {
        Self {
            frame_type: FrameType::Data,
            request_ack: false,
            network,
            to: Some(to),
            from: Some(from),
            sequence: 0,
        }
    }

    /// The header of a beacon.
    pub const fn beacon(network: u16, from: Device) -> Self {
        Self {
            frame_type: FrameType::Beacon,
            request_ack: false,
            network,
            to: None,
            from: Some(from),
            sequence: 0,
        }
    }

    /// Writes the header to the start of `buffer`, and returns its length in bytes.
    ///
    /// # Panics
    ///
    /// If it does not fit. [`MAX_LENGTH`](Self::MAX_LENGTH) bytes are always enough.
    pub fn write_to(self, buffer: &mut [u8]) -> usize {
        let one_network = self.to.is_some() && self.from.is_some();
        let control = self.frame_type as u16
            | if self.request_ack {
                Self::REQUEST_ACK
            } else {
                0
            }
            | if one_network { Self::ONE_NETWORK } else { 0 }
            | Device::mode(self.to) << 10
            | Device::mode(self.from) << 14;

        let mut length = 0;
        let mut push = |bytes: &[u8]| {
            buffer[length..][..bytes.len()].copy_from_slice(bytes);
            length += bytes.len();
        };
        push(&control.to_le_bytes());
        push(&[self.sequence]);
        if self.to.is_some() || self.from.is_some() {
            push(&self.network.to_le_bytes());
        }
        for device in [self.to, self.from].into_iter().flatten() {
            match device {
                Device::Short(address) => push(&address.to_le_bytes()),
                Device::Long(address) => push(&address.to_le_bytes()),
            }
        }
        length
    }

    /// Splits a payload into the header and what comes after it. `None` means that it
    /// starts with something else. That includes headers with encryption, and those for
    /// boards in two different networks.
    pub fn parse(payload: &[u8]) -> Option<(Self, &[u8])> {
        let (&[c0, c1, sequence], mut rest) = payload.split_first_chunk()?;
        let control = u16::from_le_bytes([c0, c1]);
        let frame_type = match control & 0b111 {
            0 => FrameType::Beacon,
            1 => FrameType::Data,
            2 => FrameType::Ack,
            3 => FrameType::Command,
            _ => return None,
        };
        let (to_mode, from_mode) = (control >> 10 & 0b11, control >> 14);
        let known =
            0b111 | Self::REQUEST_ACK | Self::ONE_NETWORK | Self::IGNORED | 0b11 << 10 | 0b11 << 14;
        if control & !known != 0 {
            return None;
        }

        // Each address has its network before it, unless they share one.
        let one_network = control & Self::ONE_NETWORK != 0;
        if one_network && (to_mode == 0 || from_mode == 0) {
            return None;
        }
        let mut network = None;
        let mut devices = [None; 2];
        for (device, mode) in devices.iter_mut().zip([to_mode, from_mode]) {
            if mode == 0 {
                continue;
            }
            if network.is_none() || !one_network {
                let (bytes, after) = rest.split_first_chunk()?;
                let found = u16::from_le_bytes(*bytes);
                if network.is_some_and(|network| network != found) {
                    return None;
                }
                network = Some(found);
                rest = after;
            }
            *device = Some(match mode {
                2 => {
                    let (bytes, after) = rest.split_first_chunk()?;
                    rest = after;
                    Device::Short(u16::from_le_bytes(*bytes))
                }
                3 => {
                    let (bytes, after) = rest.split_first_chunk()?;
                    rest = after;
                    Device::Long(u64::from_le_bytes(*bytes))
                }
                _ => return None,
            });
        }
        let [to, from] = devices;
        let header = Self {
            frame_type,
            request_ack: control & Self::REQUEST_ACK != 0,
            network: network.unwrap_or(0xffff),
            to,
            from,
            sequence,
        };
        Some((header, rest))
    }
}

impl Device {
    fn mode(device: Option<Self>) -> u16 {
        match device {
            None => 0,
            Some(Self::Short(_)) => 2,
            Some(Self::Long(_)) => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples follow the frame formats of IEEE 802.15.4-2015, section 7.
    #[test]
    fn headers_have_the_standard_layout() {
        let long = Device::Long(0x1122_3344_5566_7788);
        let short = Device::Short(0xabcd);
        let mut request = FrameHeader::data(0x1234, long, short);
        request.request_ack = true;
        request.sequence = 7;
        let ack = FrameHeader {
            frame_type: FrameType::Ack,
            request_ack: false,
            network: 0xffff,
            to: None,
            from: None,
            sequence: 7,
        };
        let cases: [(FrameHeader, &[u8]); 5] = [
            (
                request,
                &[
                    0x61, 0x8c, 7, 0x34, 0x12, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
                    0xcd, 0xab,
                ],
            ),
            (
                FrameHeader::data(0x1234, short, long),
                &[
                    0x41, 0xc8, 0, 0x34, 0x12, 0xcd, 0xab, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33,
                    0x22, 0x11,
                ],
            ),
            (
                FrameHeader::beacon(0x1234, short),
                &[0x00, 0x80, 0, 0x34, 0x12, 0xcd, 0xab],
            ),
            (
                FrameHeader {
                    frame_type: FrameType::Command,
                    from: None,
                    ..FrameHeader::data(0x1234, short, short)
                },
                &[0x03, 0x08, 0, 0x34, 0x12, 0xcd, 0xab],
            ),
            (ack, &[0x02, 0x00, 7]),
        ];
        for (header, bytes) in cases {
            let mut buffer = [0; FrameHeader::MAX_LENGTH];
            let length = header.write_to(&mut buffer);
            assert_eq!(&buffer[..length], bytes);
            assert_eq!(FrameHeader::parse(bytes), Some((header, &[][..])));
            for cut in 0..length {
                assert_eq!(FrameHeader::parse(&bytes[..cut]), None);
            }
        }

        let longest = FrameHeader::data(1, long, long);
        assert_eq!(longest.write_to(&mut [0; 21]), FrameHeader::MAX_LENGTH);
    }

    #[test]
    fn both_headers_agree() {
        let header = Header {
            network: 0x1234,
            to: 2,
            from: 1,
            sequence: 9,
        };
        let mut same = FrameHeader::data(0x1234, Device::Short(2), Device::Short(1));
        same.sequence = 9;
        let mut buffer = [0; FrameHeader::MAX_LENGTH];
        let length = same.write_to(&mut buffer);
        assert_eq!(buffer[..length], header.to_bytes());
    }

    #[test]
    fn parse_refuses_what_it_does_not_know() {
        // The network is there twice.
        let twice = [0x01, 0x88, 0, 0x34, 0x12, 2, 0, 0x34, 0x12, 1, 0, 9];
        let (header, rest) = FrameHeader::parse(&twice).unwrap();
        let expected = FrameHeader::data(0x1234, Device::Short(2), Device::Short(1));
        assert_eq!((header, rest), (expected, &[9][..]));
        let mut two_networks = twice;
        two_networks[7] = 0x35;
        assert_eq!(FrameHeader::parse(&two_networks), None);

        for control in [
            0x8849_u16, // Encrypted.
            0xa841,     // Version 2.
            0x8845,     // Multipurpose.
            0x8441,     // An address mode that does not exist.
            0x8041,     // One network, but only one address.
        ] {
            let mut frame = [0; 30];
            frame[..2].copy_from_slice(&control.to_le_bytes());
            assert_eq!(FrameHeader::parse(&frame), None, "{control:#x}");
        }
    }
}
