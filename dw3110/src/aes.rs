//! Encrypts frames with the chip's AES engine.

use embedded_hal_async::{delay::DelayNs, digital::Wait, spi::SpiDevice};

use crate::regs::{self, aes_cfg, aes_status};
use crate::{Dw3110, Error, Result};

/// How long the tag is that proves who a frame is from: see [`Dw3110::encrypt`]. These
/// are the lengths of IEEE 802.15.4.
///
/// An attacker who guesses gets one of 2³² frames accepted with four bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TagLength {
    /// Four bytes (MIC-32).
    Bytes4,
    /// Eight bytes (MIC-64).
    #[default]
    Bytes8,
    /// Sixteen bytes (MIC-128).
    Bytes16,
}

impl TagLength {
    /// The length in bytes.
    pub const fn bytes(self) -> usize {
        match self {
            Self::Bytes4 => 4,
            Self::Bytes8 => 8,
            Self::Bytes16 => 16,
        }
    }

    const fn setting(self) -> u16 {
        match self {
            Self::Bytes4 => 1,
            Self::Bytes8 => 3,
            Self::Bytes16 => 7,
        }
    }
}

/// The longest header that the chip can handle.
const MAX_HEADER: usize = 127;

/// How long the payload is, if the frame is long enough. It needs a header or a payload:
/// with nothing to protect, the chip accepts any tag.
fn payload_length(frame: &[u8], header: usize, tag: TagLength) -> Option<usize> {
    let length = frame.len().checked_sub(tag.bytes())?;
    if length == 0 {
        return None;
    }
    length.checked_sub(header)
}

impl<Spi, Irq, Delay> Dw3110<Spi, Irq, Delay>
where
    Spi: SpiDevice,
    Irq: Wait,
    Delay: DelayNs,
{
    /// Encrypts a frame with AES-128 in CCM* mode, as in IEEE 802.15.4. Then send it with
    /// [`transmit`](Self::transmit) or another call.
    ///
    /// `frame` is the header, the payload, and room for the tag. The first `header` bytes,
    /// at most 127, stay readable. The payload gets encrypted. The tag protects both.
    ///
    /// Never use a `nonce` twice with the same `key`: that gives away what is in both
    /// frames, and lets others forge frames. Put a counter in it, and the address of the
    /// sender if boards share a key. The receiver needs the same nonce, so send the counter
    /// in the header.
    ///
    /// The chip does this faster than a small processor: with an nRF52833, a frame of 100
    /// bytes takes 0.3 ms instead of 1.3 to 2 ms.
    ///
    /// # Panics
    ///
    /// If `header` is above 127, or if `frame` has no room for the header and the tag, or
    /// for nothing else than the tag.
    pub async fn encrypt(
        &mut self,
        key: &[u8; 16],
        nonce: &[u8; 13],
        header: usize,
        frame: &mut [u8],
        tag: TagLength,
    ) -> Result<(), Spi, Irq> {
        assert!(header <= MAX_HEADER, "the header is too long");
        let payload = payload_length(frame, header, tag).expect("the frame is too short");
        if frame.len() > self.config.max_payload() {
            return Err(Error::PayloadTooLong);
        }
        let plain = &frame[..header + payload];
        self.run_aes(key, nonce, (header, payload), plain, tag.setting() << 8)
            .await?;
        self.read_into(regs::RX_BUFFER.plus(header as u8), &mut frame[header..])
            .await
    }

    /// Decrypts a frame that another board encrypted: see [`encrypt`](Self::encrypt).
    /// Returns the payload.
    ///
    /// Call this after you received the `frame`. [`Error::NotAuthentic`] means that you
    /// must not trust it: it changed on the way, or has another key, nonce or
    /// [`TagLength`]. `frame` then stays as it is.
    ///
    /// An attacker can send an old frame again. Check that the counter in the nonce is
    /// higher than the last one.
    pub async fn decrypt<'a>(
        &mut self,
        key: &[u8; 16],
        nonce: &[u8; 13],
        header: usize,
        frame: &'a mut [u8],
        tag: TagLength,
    ) -> Result<&'a mut [u8], Spi, Irq> {
        // The frame came from someone else, so this must not panic.
        let Some(payload) = payload_length(frame, header, tag) else {
            return Err(Error::NotAuthentic);
        };
        if header > MAX_HEADER {
            return Err(Error::NotAuthentic);
        }
        if frame.len() > self.config.max_payload() {
            return Err(Error::PayloadTooLong);
        }
        let settings = aes_cfg::DECRYPT | tag.setting() << 8;
        self.run_aes(key, nonce, (header, payload), frame, settings)
            .await?;
        let payload = &mut frame[header..][..payload];
        self.read_into(regs::RX_BUFFER.plus(header as u8), payload)
            .await?;
        Ok(payload)
    }

    /// Runs `input` through the engine, from the transmit into the receive buffer.
    async fn run_aes(
        &mut self,
        key: &[u8; 16],
        nonce: &[u8; 13],
        (header, payload): (usize, usize),
        input: &[u8],
        settings: u16,
    ) -> Result<(), Spi, Irq> {
        self.idle().await?;
        self.write_from(regs::TX_BUFFER, input).await?;
        // The last byte goes in first. The manual doesn't say so for this register.
        let mut reversed = *key;
        reversed.reverse();
        self.write(regs::AES_KEY, &reversed).await?;
        self.write(regs::AES_STS, &[aes_status::ALL]).await?;

        // The registers from AES_CFG to AES_START, which comes last.
        let mut setup = [0; 29];
        let settings = settings | aes_cfg::CCM | aes_cfg::LOAD_KEY;
        setup[..2].copy_from_slice(&settings.to_le_bytes());
        for (at, byte) in setup[4..15].iter_mut().zip(nonce[..11].iter().rev()) {
            *at = *byte;
        }
        setup[16..18].copy_from_slice(&(payload as u16).to_le_bytes());
        setup[18..20].copy_from_slice(&[nonce[12], nonce[11]]);
        setup[20..24].copy_from_slice(&regs::DMA_TX_TO_RX_BUFFER.to_le_bytes());
        let sizes = header as u32 | (payload as u32) << 7;
        setup[24..28].copy_from_slice(&sizes.to_le_bytes());
        setup[28] = 1;
        self.write_from(regs::AES_CFG, &setup).await?;

        // The longest frame takes less than 0.1 ms.
        for _ in 0..50 {
            let [status] = self.read(regs::AES_STS).await?;
            if status & aes_status::NOT_AUTHENTIC != 0 {
                return Err(Error::NotAuthentic);
            }
            if status & aes_status::DONE != 0 {
                return Ok(());
            }
            self.delay.delay_us(10).await;
        }
        Err(Error::NoResponse)
    }
}
