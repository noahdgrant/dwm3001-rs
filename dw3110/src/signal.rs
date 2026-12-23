/// How strongly a frame came in, estimated by the chip from the preamble.
///
/// If the [first path](Self::first_path_dbm) is much weaker than the
/// [whole signal](Self::power_dbm), the direct signal is weak and reflections are
/// strong. The chip may then time a reflection in some frames, which makes a
/// distance too long. Moving or turning a board can help.
///
/// The opposite proves nothing. When the chip misses the direct signal
/// altogether, the strong reflection *is* the first path. In one of our tests, the
/// best distances came with 10 dB between the two, and distances that were 0.3 m or
/// more too long with less than 2 dB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Signal {
    /// IP_CAREA, the power of all paths together.
    area: u32,
    /// IP_FP1M to IP_FP3M, the magnitude at the first path. Two fractional bits.
    first_path: [u32; 3],
    /// IP_NACC, the number of preamble symbols that the others add up.
    symbols: u16,
    /// DGC_DECISION, the receiver gain in steps of 6 dB.
    gain: u8,
}

/// How many bytes of diagnostics [`Signal::new`] needs, from CIA_DIAG_0 to
/// IP_DIAG_12.
pub(crate) const DIAGNOSTICS: usize = 0x5c - 0x20;

impl Signal {
    /// `diagnostics` starts at CIA_DIAG_0 (0x0C:20).
    pub(crate) fn new(diagnostics: &[u8; DIAGNOSTICS], dgc_dbg: u32) -> Self {
        let word = |register: usize| {
            let at = register - 0x20;
            let mut bytes = [0; 4];
            bytes.copy_from_slice(&diagnostics[at..at + 4]);
            u32::from_le_bytes(bytes)
        };
        Self {
            area: word(0x2c) & 0x1_ffff,
            first_path: [0x30, 0x34, 0x38].map(|register| word(register) & 0x3f_ffff),
            symbols: word(0x58) as u16 & 0xfff,
            gain: (dgc_dbg >> 28) as u8 & 7,
        }
    }

    /// The power of the whole signal in dBm, with all its reflections.
    ///
    /// This is negative infinity if the chip heard too little of the preamble to
    /// tell, which happens with short preambles.
    pub fn power_dbm(&self) -> f32 {
        // Section 4.7.2.
        self.dbm(self.area as f32 * (1u32 << 21) as f32)
    }

    /// The power in dBm of the part that came in first, which is the part that
    /// sets the receive time.
    pub fn first_path_dbm(&self) -> f32 {
        // Section 4.7.1.
        self.dbm(
            self.first_path
                .iter()
                .map(|&f| square(f as f32 / 4.0))
                .sum(),
        )
    }

    fn dbm(&self, power: f32) -> f32 {
        // The constant for a 64 MHz pulse repetition frequency.
        10.0 * libm::log10f(power / square(f32::from(self.symbols))) + 6.0 * f32::from(self.gain)
            - 121.7
    }
}

fn square(x: f32) -> f32 {
    x * x
}
