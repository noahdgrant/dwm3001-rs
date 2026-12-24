//! AES-128: who does it, and what this crate builds from it.

use core::fmt;

use aes::cipher::{BlockCipherEncrypt, KeyInit};

/// Encrypts single blocks with AES-128. Everything else that a session needs is built from
/// that.
///
/// [`SoftwareAes`] works everywhere, but takes long on a microcontroller. Implement this
/// for the hardware that yours has, and give it to
/// [`Session::with_aes`](crate::Session::with_aes).
///
/// Check it with this example from the standard (FIPS 197, appendix C.1):
///
/// ```
/// use uwb_session::{Aes128, SoftwareAes};
///
/// # let mut aes = SoftwareAes::default();
/// let key = 0x000102030405060708090a0b0c0d0e0f_u128.to_be_bytes();
/// let mut block = 0x00112233445566778899aabbccddeeff_u128.to_be_bytes();
/// aes.encrypt(&key, &mut block);
/// assert_eq!(block, 0x69c4e0d86a7b0430d8cdb78070b4c55a_u128.to_be_bytes());
/// ```
pub trait Aes128 {
    /// Encrypts the block in place. Key and block are in the usual byte order, that of the
    /// standard.
    ///
    /// This has to be done when it returns: it takes too little time to be async. It cannot
    /// fail, so try again or panic if the hardware does.
    ///
    /// All blocks after [`Session::with_aes`](crate::Session::with_aes) have the same key.
    /// If it takes long to load, or to prepare, keep it and compare it with the next one.
    fn encrypt(&mut self, key: &[u8; 16], block: &mut [u8; 16]);
}

/// So a session can borrow the hardware, and give it back at its end.
impl<A: Aes128 + ?Sized> Aes128 for &mut A {
    fn encrypt(&mut self, key: &[u8; 16], block: &mut [u8; 16]) {
        (**self).encrypt(key, block);
    }
}

/// AES-128 without hardware, by the [`aes`] crate.
///
/// `Debug` and `defmt` do not show the key.
#[derive(Clone, Default)]
pub struct SoftwareAes {
    /// The last key, and what it expands to. That takes about as long as a block.
    prepared: Option<([u8; 16], aes::Aes128)>,
}

impl Aes128 for SoftwareAes {
    fn encrypt(&mut self, key: &[u8; 16], block: &mut [u8; 16]) {
        if self.prepared.as_ref().is_none_or(|(old, _)| old != key) {
            self.prepared = None;
        }
        let (_, cipher) = self
            .prepared
            .get_or_insert_with(|| (*key, aes::Aes128::new(key.into())));
        cipher.encrypt_block(block.into());
    }
}

impl fmt::Debug for SoftwareAes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SoftwareAes(..)")
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for SoftwareAes {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "SoftwareAes(..)");
    }
}

pub(crate) const TAG_LENGTH: usize = 8;

/// An AES-128 key, and who works with it.
pub(crate) struct Cipher<'a, A> {
    pub(crate) aes: &'a mut A,
    pub(crate) key: &'a [u8; 16],
}

impl<A: Aes128> Cipher<'_, A> {
    fn encrypt(&mut self, mut block: [u8; 16]) -> [u8; 16] {
        self.aes.encrypt(self.key, &mut block);
        block
    }

    /// AES-CMAC (RFC 4493).
    pub(crate) fn cmac(&mut self, message: &[u8]) -> [u8; 16] {
        let double = |block: [u8; 16]| {
            let number = u128::from_be_bytes(block);
            let carry = (number >> 127) * 0x87;
            (number << 1 ^ carry).to_be_bytes()
        };
        let mut subkey = double(self.encrypt([0; 16]));

        let last_length = match message.len() % 16 {
            0 if !message.is_empty() => 16,
            rest => rest,
        };
        let (blocks, last) = message.split_at(message.len() - last_length);
        if last_length < 16 {
            subkey = double(subkey);
            subkey[last_length] ^= 0x80;
        }
        let mut mac = self.cbc_mac([0; 16], blocks);
        xor(&mut mac, last);
        xor(&mut mac, &subkey);
        self.encrypt(mac)
    }

    /// Encrypts the payload with AES-CCM, and returns the tag. The nonce has 13 bytes, so
    /// the payload can have up to 65535.
    pub(crate) fn ccm_encrypt(
        &mut self,
        nonce: &[u8; 13],
        header: &[u8],
        payload: &mut [u8],
    ) -> [u8; TAG_LENGTH] {
        let tag = self.ccm_tag(nonce, header, payload);
        self.ccm_stream(nonce, payload);
        tag
    }

    /// Decrypts the payload with AES-CCM, and returns whether the tag is right. If it is
    /// not, do not use the payload.
    #[must_use]
    pub(crate) fn ccm_decrypt(
        &mut self,
        nonce: &[u8; 13],
        header: &[u8],
        payload: &mut [u8],
        tag: &[u8; TAG_LENGTH],
    ) -> bool {
        self.ccm_stream(nonce, payload);
        let expected = self.ccm_tag(nonce, header, payload);
        // Always look at all bytes, so that the time does not tell which one is wrong.
        let difference = expected.iter().zip(tag).fold(0, |all, (a, b)| all | a ^ b);
        core::hint::black_box(difference) == 0
    }

    /// The tag for a decrypted payload.
    fn ccm_tag(&mut self, nonce: &[u8; 13], header: &[u8], payload: &[u8]) -> [u8; TAG_LENGTH] {
        /// There is a header, the tag has 8 bytes, and the length of the payload 2.
        const FLAGS: u8 = 1 << 6 | ((TAG_LENGTH as u8 - 2) / 2) << 3 | 1;
        debug_assert!((1..0xff00).contains(&header.len()));

        let mut mac = self.encrypt(ccm_block(FLAGS, nonce, payload.len() as u16));
        // The length of the header comes first, in the same block.
        let (first, rest) = header.split_at(header.len().min(14));
        xor(&mut mac, &(header.len() as u16).to_be_bytes());
        xor(&mut mac[2..], first);
        mac = self.encrypt(mac);
        mac = self.cbc_mac(mac, rest);
        mac = self.cbc_mac(mac, payload);
        xor(&mut mac, &self.ccm_key_stream(nonce, 0));
        let (tag, _) = mac.split_at(TAG_LENGTH);
        tag.try_into().expect("the tag is shorter than a block")
    }

    /// Encrypts or decrypts the payload.
    fn ccm_stream(&mut self, nonce: &[u8; 13], payload: &mut [u8]) {
        for (counter, block) in (1..).zip(payload.chunks_mut(16)) {
            xor(block, &self.ccm_key_stream(nonce, counter));
        }
    }

    fn ccm_key_stream(&mut self, nonce: &[u8; 13], counter: u16) -> [u8; 16] {
        self.encrypt(ccm_block(1, nonce, counter))
    }

    /// Goes on with a CBC-MAC. The last block is filled up with zeros.
    fn cbc_mac(&mut self, mut mac: [u8; 16], message: &[u8]) -> [u8; 16] {
        for block in message.chunks(16) {
            xor(&mut mac, block);
            mac = self.encrypt(mac);
        }
        mac
    }
}

fn ccm_block(flags: u8, nonce: &[u8; 13], last: u16) -> [u8; 16] {
    let mut block = [0; 16];
    block[0] = flags;
    block[1..14].copy_from_slice(nonce);
    block[14..].copy_from_slice(&last.to_be_bytes());
    block
}

/// Changes as many bytes as the shorter one has.
fn xor(bytes: &mut [u8], other: &[u8]) {
    for (byte, other) in bytes.iter_mut().zip(other) {
        *byte ^= other;
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use ccm::Ccm;
    use ccm::aead::AeadInOut;
    use ccm::consts::{U8, U13};
    use cmac::{Cmac, Mac};

    use super::*;
    use crate::tests::{Random, hex};

    fn cipher<'a>(aes: &'a mut SoftwareAes, key: &'a [u8; 16]) -> Cipher<'a, SoftwareAes> {
        Cipher { aes, key }
    }

    /// RFC 4493, section 4.
    #[test]
    fn cmac_matches_the_standard() {
        let key = hex("2b7e151628aed2a6abf7158809cf4f3c").try_into().unwrap();
        let message = hex(
            "6bc1bee22e409f96e93d7e117393172a ae2d8a571e03ac9c9eb76fac45af8e51
             30c81c46a35ce411e5fbc1191a0a52ef f69f2445df4f9b17ad2b417be66c3710",
        );
        for (length, mac) in [
            (0, "bb1d6929e95937287fa37d129b756746"),
            (16, "070a16b46b4d4144f79bdd9dd04a287c"),
            (40, "dfa66747de9ae63030ca32611497c827"),
            (64, "51f0bebf7e3b9d92fc49741779363cfe"),
        ] {
            let mut aes = SoftwareAes::default();
            let found = cipher(&mut aes, &key).cmac(&message[..length]);
            assert_eq!(found[..], hex(mac), "{length}");
        }
    }

    /// RFC 3610, packet vector 1.
    #[test]
    fn ccm_matches_the_standard() {
        let key = hex("c0c1c2c3c4c5c6c7c8c9cacbcccdcecf").try_into().unwrap();
        let nonce = hex("00000003020100a0a1a2a3a4a5").try_into().unwrap();
        let header = hex("0001020304050607");
        let plain: Vec<u8> = (8..=0x1e).collect();
        let mut payload = plain.clone();
        let mut aes = SoftwareAes::default();
        let mut cipher = cipher(&mut aes, &key);
        let tag = cipher.ccm_encrypt(&nonce, &header, &mut payload);
        assert_eq!(
            payload,
            hex("588c979a61c663d2f066d0c2c0f989806d5f6b61dac384")
        );
        assert_eq!(tag[..], hex("17e8d12cfdf926e0"));
        assert!(cipher.ccm_decrypt(&nonce, &header, &mut payload, &tag));
        assert_eq!(payload, plain);
    }

    /// Of all lengths that a frame can have, and more.
    #[test]
    fn matches_the_other_crates() {
        let mut random = Random(1);
        let mut aes = SoftwareAes::default();
        for length in 0..130 {
            let mut bytes = [0; 130 + 130 + 16 + 13];
            bytes.fill_with(|| random.next() as u8);
            let (message, rest) = bytes.split_at(130);
            let (header, rest) = rest.split_at(130);
            let (key, nonce) = rest.split_at(16);
            let key: [u8; 16] = key.try_into().unwrap();
            let nonce: [u8; 13] = nonce.try_into().unwrap();
            let mut cipher = cipher(&mut aes, &key);
            let message = &message[..length];

            let mut mac = Cmac::<aes::Aes128>::new(&key.into());
            mac.update(message);
            assert_eq!(cipher.cmac(message)[..], mac.finalize().into_bytes()[..]);

            for header_length in [1, 13, 14, 15, 28, 30, 31, 130 - length.min(129)] {
                let header = &header[..header_length];
                let mut expected = message.to_vec();
                let expected_tag = Ccm::<aes::Aes128, U8, U13>::new(&key.into())
                    .encrypt_inout_detached(&nonce.into(), header, expected.as_mut_slice().into())
                    .unwrap();
                let mut payload = message.to_vec();
                let tag = cipher.ccm_encrypt(&nonce, header, &mut payload);
                assert_eq!(payload, expected);
                assert_eq!(tag[..], expected_tag[..]);

                let mut decrypted = payload.clone();
                assert!(cipher.ccm_decrypt(&nonce, header, &mut decrypted, &tag));
                assert_eq!(decrypted, message);
                for bit in 0..64 {
                    let mut wrong = tag;
                    wrong[bit / 8] ^= 1 << (bit % 8);
                    let mut payload = payload.clone();
                    assert!(!cipher.ccm_decrypt(&nonce, header, &mut payload, &wrong));
                }
            }
        }
    }

    #[test]
    fn a_new_key_replaces_the_old_one() {
        let mut aes = SoftwareAes::default();
        let encrypt = |aes: &mut SoftwareAes, key| {
            let mut block = [0; 16];
            aes.encrypt(&[key; 16], &mut block);
            block
        };
        let first = encrypt(&mut aes, 1);
        assert_ne!(encrypt(&mut aes, 2), first);
        assert_eq!(encrypt(&mut aes, 1), first);
    }
}
