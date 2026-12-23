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
/// IEEE 802.15.4 data frame with short addresses, in one network.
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
