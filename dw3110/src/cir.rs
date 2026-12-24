use core::ops::Range;

/// One of the two channel impulse responses (CIR) that the chip works out for a
/// frame: see [`Dw3110::read_cir`](crate::Dw3110::read_cir).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Cir {
    /// From the preamble. Every frame has this one.
    Preamble,
    /// From the scrambled timestamp sequence, which needs
    /// [`Config::sts`](crate::Config::sts).
    Sts,
}

impl Cir {
    /// How many samples there are. One lasts for half a period of 499.2 MHz, which is
    /// 1.0016 ns, or 30 cm of distance.
    #[allow(clippy::len_without_is_empty)]
    pub const fn len(self) -> usize {
        match self {
            // One symbol.
            Cir::Preamble => 1016,
            Cir::Sts => 512,
        }
    }

    /// Where samples are in the chip's memory. Panics if they do not exist.
    pub(crate) fn place(self, samples: Range<usize>) -> u16 {
        assert!(samples.end <= self.len(), "there are not that many samples");
        let first = match self {
            Cir::Preamble => 0,
            Cir::Sts => 1024,
        };
        first + samples.start as u16
    }
}

/// A sample of a channel impulse response: a complex number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct CirSample {
    /// The real part.
    pub re: i32,
    /// The imaginary part.
    pub im: i32,
}

impl CirSample {
    /// How many bytes a sample takes in the chip's memory.
    pub(crate) const BYTES: usize = 6;

    pub(crate) fn from_bytes(bytes: &[u8]) -> Self {
        let part = |at: usize| {
            let [a, b, c] = [bytes[at], bytes[at + 1], bytes[at + 2]];
            i32::from_le_bytes([0, a, b, c]) >> 8
        };
        Self {
            re: part(0),
            im: part(3),
        }
    }

    /// The strength of the signal in this sample. There is no unit: compare it with
    /// other samples of the same frame.
    pub fn magnitude(self) -> f32 {
        libm::hypotf(self.re as f32, self.im as f32)
    }
}

/// What the chip found in a channel impulse response.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct CirPaths {
    /// Where the signal came in first, which sets the receive time. In samples, with a
    /// fraction.
    pub first: f32,
    /// The strongest sample. The chip only estimates the strengths, so with several that
    /// are about the same, this may be another one of them.
    pub peak: usize,
}

impl CirPaths {
    /// From the registers with the peak and the first path.
    pub(crate) fn new(cir: Cir, peak: u32, first: u32) -> Self {
        let (peak_mask, first_mask) = match cir {
            Cir::Preamble => (0x3ff, 0xffff),
            Cir::Sts => (0x1ff, 0x7fff),
        };
        Self {
            first: (first & first_mask) as f32 / 64.0,
            peak: (peak >> 21 & peak_mask) as usize,
        }
    }
}
