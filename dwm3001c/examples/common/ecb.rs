//! AES-128 with the nRF52833's ECB peripheral, for `uwb-session`. It takes about 7 µs for
//! a block. In software that is about 90 µs, which is too slow for slots of 2 ms.

use core::sync::atomic::{Ordering, fence};

use dwm3001c::BleResources;
use dwm3001c::embassy_nrf::pac;
use uwb_session::Aes128;

/// The peripheral, and the memory that it works on.
pub struct Ecb {
    /// Embassy has no type for the peripheral. Only one `Ecb` can have these, and Bluetooth,
    /// whose controller uses the same peripheral, cannot run without them.
    _ble: BleResources,
    data: Data,
}

/// What the peripheral expects in RAM.
#[repr(C, align(4))]
struct Data {
    key: [u8; 16],
    input: [u8; 16],
    output: [u8; 16],
}

impl Ecb {
    /// Checks that it works.
    pub fn new(ble: BleResources) -> Self {
        let mut ecb = Self {
            _ble: ble,
            data: Data {
                key: [0; 16],
                input: [0; 16],
                output: [0; 16],
            },
        };
        // The example of the standard: FIPS 197, appendix C.1.
        let key = 0x000102030405060708090a0b0c0d0e0f_u128.to_be_bytes();
        let mut block = 0x00112233445566778899aabbccddeeff_u128.to_be_bytes();
        ecb.encrypt(&key, &mut block);
        let expected = 0x69c4e0d86a7b0430d8cdb78070b4c55a_u128.to_be_bytes();
        defmt::assert_eq!(block, expected, "the AES peripheral is wrong");
        ecb
    }
}

impl Aes128 for Ecb {
    fn encrypt(&mut self, key: &[u8; 16], block: &mut [u8; 16]) {
        self.data.key = *key;
        self.data.input = *block;
        let data = &raw mut self.data;

        let ecb = pac::ECB;
        ecb.events_endecb().write_value(0);
        ecb.events_errorecb().write_value(0);
        ecb.ecbdataptr().write_value(data as u32);
        // The peripheral must see the input.
        fence(Ordering::SeqCst);
        ecb.tasks_startecb().write_value(1);
        while ecb.events_endecb().read() == 0 {
            // Only Bluetooth can cause this.
            defmt::assert_eq!(ecb.events_errorecb().read(), 0, "AES was interrupted");
        }
        fence(Ordering::SeqCst);
        // SAFETY: `data` comes from a `&mut` and is still valid. The peripheral is done with
        // it. The compiler does not know that something changed it, hence `volatile`.
        *block = unsafe { (&raw const (*data).output).read_volatile() };
    }
}
