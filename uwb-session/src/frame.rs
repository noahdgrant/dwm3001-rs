//! Data frames: the 802.15.4 header, and the encryption of what comes after it.

use core::fmt;
use core::ops::Deref;

use aes::Aes128;
use ccm::aead::AeadInOut;
use ccm::consts::{U8, U13};
use ccm::{Ccm, KeyInit};

use crate::ReadError;

/// AES-CCM* with a 64-bit tag, security level 6 of 802.15.4.
type Cipher = Ccm<Aes128, U8, U13>;

/// The longest frame, without the FCS.
const MAX_LENGTH: usize = 125;
const TAG_LENGTH: usize = 8;
/// A data frame with security and IEs, with a short destination address, and without
/// sequence number and source address.
const FRAME_CONTROL: [u8; 2] = 0x2b49_u16.to_le_bytes();
const SECURITY_LEVEL: u8 = 6;
/// The security level, without frame counter and key identifier.
const SECURITY_CONTROL: u8 = 1 << 5 | SECURITY_LEVEL;
const BROADCAST: u16 = 0xffff;
const OUI: [u8; 3] = [0xff, 0x18, 0x5a];

/// Header IEs: length in bits 0 to 6, ID in bits 7 to 14.
const HEADER_VENDOR: u16 = 0;
const HEADER_END: u16 = 0x7e;
/// OUI, padding, session ID and STS index.
const HEADER_IE_LENGTH: u16 = 19;
const PADDING: [u8; 8] = [8; 8];
/// Bit 15 is set in payload IEs only.
const PAYLOAD_IE: u16 = 1 << 15;
/// Payload IEs: length in bits 0 to 10, group in bits 11 to 14.
const PAYLOAD_VENDOR: u16 = 2;
const PAYLOAD_END: u16 = 15;
/// Everything before the encrypted part, as this crate writes it.
const HEADER_LENGTH: usize = 28;

/// A data frame, ready to send.
///
/// It derefs to the bytes to give to the radio. The radio adds the FCS.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    bytes: [u8; MAX_LENGTH],
    length: usize,
}

impl Deref for Frame {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Frame").field(&&**self).finish()
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Frame {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "Frame({=[u8]:#04x})", &**self);
    }
}

/// The kinds of messages in data frames.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Kind {
    Control = 3,
    Report = 4,
    Result = 5,
}

/// What identifies a frame, on both sides.
pub(crate) struct Envelope<'a> {
    pub(crate) key: &'a [u8; 16],
    pub(crate) session_id: u32,
    pub(crate) kind: Kind,
    pub(crate) sender: u16,
    pub(crate) receiver: u16,
    /// The slot in the round.
    pub(crate) slot: u8,
}

impl Envelope<'_> {
    /// Static STS uses the slot in the round as the counter, so nonces repeat in
    /// every round. The protocol demands that.
    fn nonce(&self) -> [u8; 13] {
        let mut nonce = [0; 13];
        nonce[6..8].copy_from_slice(&self.sender.to_be_bytes());
        nonce[8..12].copy_from_slice(&u32::from(self.slot).to_be_bytes());
        nonce[12] = SECURITY_LEVEL;
        nonce
    }

    /// Writes a frame. `body` pushes what comes after the message type.
    pub(crate) fn write(&self, index: u32, body: impl FnOnce(&mut Frame)) -> Frame {
        let mut frame = Frame {
            bytes: [0; MAX_LENGTH],
            length: 0,
        };
        frame.push(&FRAME_CONTROL);
        frame.push(&self.receiver.to_le_bytes());
        frame.push(&[SECURITY_CONTROL]);
        frame.push(&(HEADER_VENDOR << 7 | HEADER_IE_LENGTH).to_le_bytes());
        frame.push(&OUI);
        frame.push(&PADDING);
        frame.push(&self.session_id.to_le_bytes());
        frame.push(&index.to_le_bytes());
        frame.push(&(HEADER_END << 7).to_le_bytes());

        // The descriptor holds the length, which is not known yet.
        frame.push(&[0; 2]);
        let start = frame.length;
        frame.push(&OUI);
        frame.push(&[self.kind as u8]);
        body(&mut frame);
        let length = (frame.length - start) as u16;
        let descriptor = PAYLOAD_IE | PAYLOAD_VENDOR << 11 | length;
        frame.bytes[start - 2..start].copy_from_slice(&descriptor.to_le_bytes());

        let (header, rest) = frame.bytes.split_at_mut(HEADER_LENGTH);
        let payload = &mut rest[..frame.length - HEADER_LENGTH];
        let tag = Cipher::new(self.key.into())
            .encrypt_inout_detached(&self.nonce().into(), header, payload.into())
            .expect("a frame is shorter than what the cipher can take");
        frame.push(&tag);
        frame
    }

    /// Checks and decrypts a frame. Returns its STS index, and the message after its
    /// type.
    ///
    /// With an `index`, the frame must have that one. Nothing from the frame leaves
    /// this function before the tag was checked.
    pub(crate) fn read<'b>(
        &self,
        frame: &[u8],
        index: Option<u32>,
        buffer: &'b mut [u8; MAX_LENGTH],
    ) -> Result<(u32, &'b [u8]), ReadError> {
        if frame.len() > MAX_LENGTH {
            return Err(ReadError::NotAFrame);
        }
        let header = Header::parse(frame).ok_or(ReadError::NotAFrame)?;
        if header.receiver != self.receiver && header.receiver != BROADCAST {
            return Err(ReadError::WrongAddress);
        }
        if header.session_id != self.session_id {
            return Err(ReadError::WrongSession);
        }
        if index.is_some_and(|index| index != header.index) {
            return Err(ReadError::WrongIndex);
        }

        let payload = &mut buffer[..header.encrypted.len()];
        payload.copy_from_slice(header.encrypted);
        Cipher::new(self.key.into())
            .decrypt_inout_detached(
                &self.nonce().into(),
                header.authenticated,
                (&mut *payload).into(),
                header.tag.into(),
            )
            .map_err(|_| ReadError::NotAuthentic)?;
        Ok((header.index, find_message(payload, self.kind)?))
    }
}

impl Frame {
    /// The messages of this crate always fit.
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.bytes[self.length..][..bytes.len()].copy_from_slice(bytes);
        self.length += bytes.len();
    }
}

/// The parts of a received frame, not authenticated yet.
struct Header<'a> {
    receiver: u16,
    session_id: u32,
    index: u32,
    authenticated: &'a [u8],
    encrypted: &'a [u8],
    tag: &'a [u8; TAG_LENGTH],
}

impl<'a> Header<'a> {
    fn parse(frame: &'a [u8]) -> Option<Self> {
        let (&[c0, c1, r0, r1, security], mut rest) = frame.split_first_chunk()?;
        if [c0, c1] != FRAME_CONTROL || security != SECURITY_CONTROL {
            return None;
        }

        let mut ours = None;
        loop {
            let (descriptor, after) = take_u16(rest)?;
            if descriptor & PAYLOAD_IE != 0 {
                return None;
            }
            let (id, length) = (descriptor >> 7, descriptor & 0x7f);
            let (content, after) = after.split_at_checked(length.into())?;
            rest = after;
            if id == HEADER_END {
                if length != 0 {
                    return None;
                }
                break;
            }
            if id == HEADER_VENDOR
                && let Some(content) = content.strip_prefix(&OUI)
            {
                let content: &[u8; HEADER_IE_LENGTH as usize - OUI.len()] =
                    content.try_into().ok()?;
                if ours.replace(content).is_some() {
                    return None;
                }
            }
        }
        // The padding can have any value.
        let &[.., s0, s1, s2, s3, i0, i1, i2, i3] = ours?;
        let (encrypted, tag) = rest.split_last_chunk()?;
        Some(Self {
            receiver: u16::from_le_bytes([r0, r1]),
            session_id: u32::from_le_bytes([s0, s1, s2, s3]),
            index: u32::from_le_bytes([i0, i1, i2, i3]),
            authenticated: &frame[..frame.len() - rest.len()],
            encrypted,
            tag,
        })
    }
}

/// Finds the message in the decrypted payload, and returns what comes after its type.
fn find_message(mut payload: &[u8], kind: Kind) -> Result<&[u8], ReadError> {
    let mut ours = None;
    while !payload.is_empty() {
        let (descriptor, rest) = take_u16(payload).ok_or(ReadError::BadMessage)?;
        if descriptor & PAYLOAD_IE == 0 {
            return Err(ReadError::BadMessage);
        }
        let (group, length) = (descriptor >> 11 & 0xf, descriptor & 0x7ff);
        if group == PAYLOAD_END {
            break;
        }
        let (content, rest) = rest
            .split_at_checked(length.into())
            .ok_or(ReadError::BadMessage)?;
        payload = rest;
        if group == PAYLOAD_VENDOR
            && let Some(content) = content.strip_prefix(&OUI)
            && ours.replace(content).is_some()
        {
            return Err(ReadError::BadMessage);
        }
    }
    let (&found, body) = ours
        .ok_or(ReadError::WrongMessage)?
        .split_first()
        .ok_or(ReadError::BadMessage)?;
    // The upper four bits are reserved.
    if found & 0xf != kind as u8 {
        return Err(ReadError::WrongMessage);
    }
    Ok(body)
}

fn take_u16(bytes: &[u8]) -> Option<(u16, &[u8])> {
    let (&bytes, rest) = bytes.split_first_chunk()?;
    Some((u16::from_le_bytes(bytes), rest))
}

/// A buffer for [`Envelope::read`].
pub(crate) const fn buffer() -> [u8; MAX_LENGTH] {
    [0; MAX_LENGTH]
}
