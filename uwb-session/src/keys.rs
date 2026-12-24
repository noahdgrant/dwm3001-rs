//! The keys of a session with static STS.

use core::fmt;

use aes::Aes128;
use cmac::{Cmac, KeyInit, Mac};

use crate::Params;

/// Every session with static STS starts from this key.
const ROOT_KEY: &[u8; 16] = b"StaticTSStaticTS";

/// Key and V of the scrambled timestamp sequence (STS) of one ranging frame.
///
/// Give both to the radio before *every* ranging frame, for sending and for
/// receiving. The last 32 bits of V are a counter that the radio changes during a
/// frame, so what is left in it does not fit the next one.
///
/// `Debug` and `defmt` do not show the values.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Sts {
    /// The AES-128 key, in the usual byte order.
    pub key: [u8; 16],
    /// V, also called the nonce, as a number: its first byte is the most significant.
    pub v: u128,
}

impl fmt::Debug for Sts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sts(..)")
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Sts {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "Sts(..)");
    }
}

/// What a session derives from its parameters. It has no `Debug`, to keep the keys
/// out of logs.
#[derive(Clone)]
pub(crate) struct Keys {
    authentication_key: [u8; 16],
    authentication_iv: [u8; 16],
    pub(crate) payload_key: [u8; 16],
    /// The STS index of the first slot of the session.
    pub(crate) initial_index: u32,
}

impl Keys {
    pub(crate) fn new(params: &Params) -> Self {
        let digest = cmac(&[0; 16], &params.digest_input());
        let protection_key = derive(ROOT_KEY, b"DataPrtK", &digest);
        let seed = derive(&protection_key, b"StsIndIn", &digest);

        // The last 12 bytes of the digest, and a counter that stays zero with static
        // STS.
        let mut context = [0; 16];
        context[..12].copy_from_slice(&digest[4..]);
        let [.., i0, i1, i2, i3] = seed;
        Self {
            authentication_key: derive(&protection_key, b"DerAuthK", &context),
            authentication_iv: derive(&protection_key, b"DerAuthI", &context),
            payload_key: derive(&protection_key, b"DerPaylK", &context),
            initial_index: u32::from_be_bytes([i0, i1, i2, i3]) & 0x7fff_ffff,
        }
    }

    pub(crate) fn sts(&self, params: &Params, slot: u8) -> Sts {
        let mut v = [0; 16];
        v[..8].copy_from_slice(&params.v_upper.0);
        // Static STS counts the slots of the round, not those of the session.
        v[8..12].copy_from_slice(&u32::from(slot).to_be_bytes());
        v[12..].copy_from_slice(&self.authentication_iv[12..]);
        v[12] &= 0x7f;
        Sts {
            key: self.authentication_key,
            v: u128::from_be_bytes(v),
        }
    }
}

fn derive(key: &[u8; 16], label: &[u8; 8], context: &[u8; 16]) -> [u8; 16] {
    let mut message = [0; 32];
    message[..4].copy_from_slice(&1_u32.to_be_bytes());
    message[4..12].copy_from_slice(label);
    message[12..28].copy_from_slice(context);
    message[28..].copy_from_slice(&128_u32.to_be_bytes());
    cmac(key, &message)
}

fn cmac(key: &[u8; 16], message: &[u8]) -> [u8; 16] {
    let mut mac = Cmac::<Aes128>::new(key.into());
    mac.update(message);
    mac.finalize().into_bytes().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{hex, round_params, vector_params};

    /// Sections 11.1 and 11.3 of PROTOCOL.md.
    #[test]
    fn keys_match_the_vectors() {
        let cases = [
            (
                vector_params(),
                "02 00 00 09 07 d0 00 03 0a 02 00 01 03 01 23 45 67",
                "a0 43 90 cf 8a 33 f6 eb 7e 2f c3 78 87 b6 b2 a3",
                "f3 21 6c 87 d0 c6 93 2e 39 57 b4 81 fa b8 b2 09",
                "8b 54 37 6e 7c d7 a5 d6 6b d1 20 00 97 27 41 19",
                "dd 98 97 f2 b8 5c 9d c8 a7 de c0 1c ca 5b 61 db",
                "a5 5f ab 83 b6 20 f9 f6 a4 7c db 72 91 7c 73 8a",
                0x0b9b_be78,
            ),
            (
                round_params(),
                "02 00 00 09 07 d0 00 03 0a 02 00 01 03 89 ab cd ef",
                "b5 28 c9 df 27 80 a2 ce 13 0e 03 dd 99 9b e7 f1",
                "f7 69 7c 24 fd cd 49 f0 65 8e 5b e4 a3 1e a4 1f",
                "36 ff 16 87 74 90 53 41 24 1f 5d 6a b6 33 e9 42",
                "66 d6 fb 97 de d8 06 85 e5 09 83 ac 9f aa 6f aa",
                "3d b8 ad a7 b6 99 83 d0 05 6a 54 f4 53 66 b5 74",
                0x1496_1848,
            ),
        ];
        for (params, input, digest, protection_key, iv, key, payload_key, index) in cases {
            assert_eq!(params.digest_input()[..], hex(input));
            let found = cmac(&[0; 16], &params.digest_input());
            assert_eq!(found[..], hex(digest));
            let found = derive(ROOT_KEY, b"DataPrtK", &found);
            assert_eq!(found[..], hex(protection_key));

            let keys = Keys::new(&params);
            assert_eq!(keys.authentication_iv[..], hex(iv));
            assert_eq!(keys.authentication_key[..], hex(key));
            assert_eq!(keys.payload_key[..], hex(payload_key));
            assert_eq!(keys.initial_index, index);
        }
    }

    #[test]
    fn the_seed_matches_the_vector() {
        let digest = cmac(&[0; 16], &round_params().digest_input());
        let protection_key = derive(ROOT_KEY, b"DataPrtK", &digest);
        let seed = derive(&protection_key, b"StsIndIn", &digest);
        assert_eq!(
            seed[..],
            hex("7a 0a 2a e8 fe 91 a0 50 7a 88 35 83 94 96 18 48")
        );
    }

    /// RFC 4493, section 4.
    #[test]
    fn cmac_matches_the_standard() {
        let key: [u8; 16] = hex("2b7e151628aed2a6abf7158809cf4f3c").try_into().unwrap();
        assert_eq!(cmac(&key, &[])[..], hex("bb1d6929e95937287fa37d129b756746"));
    }
}
