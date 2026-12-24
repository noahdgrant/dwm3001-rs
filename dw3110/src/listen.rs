//! Receives one frame after the other, with the chip's two buffers.

use core::future::{Future, pending};
use core::pin::pin;

use embedded_hal_async::{delay::DelayNs, digital::Wait, spi::SpiDevice};

use crate::regs::{self, Command, rdb_status, status};
use crate::{BadFrame, Dw3110, Error, Format, Frame, Result, State, StsFrame, Waited};

/// Receives frames one after the other: see [`Dw3110::listen`].
pub struct Listener<'a, Spi, Irq, Delay> {
    radio: &'a mut Dw3110<Spi, Irq, Delay>,
}

impl<Spi, Irq, Delay> Dw3110<Spi, Irq, Delay>
where
    Spi: SpiDevice,
    Irq: Wait,
    Delay: DelayNs,
{
    /// Receives one frame after the other, and misses fewer of them than
    /// [`receive`](Self::receive) in a loop. Use this if many boards send, or one that
    /// sends often.
    ///
    /// The chip has two buffers. It receives into one while the processor reads the
    /// other. We sent 12 bytes every 0.4 ms to an nRF52833 with a 32 MHz SPI bus: this
    /// received 2499 of 2500 frames, and a loop only half of them.
    ///
    /// Drop the [`Listener`] to stop. The receiver stays on until the next call.
    pub async fn listen(&mut self) -> Result<Listener<'_, Spi, Irq, Delay>, Spi, Irq> {
        self.prepare().await?;
        self.set_format(Format::DataTwoBuffers).await?;
        self.sniff(true).await?;
        self.set_filter(self.frame_types).await?;
        self.set_rx_timeout((0, 0)).await?;
        self.write(regs::RDB_STATUS, &[0xff]).await?;
        self.write_u32(regs::SYS_ENABLE, status::RX_ENDED | status::REJECTED)
            .await?;
        self.state = State::Busy;
        self.command(Command::Rx).await?;
        Ok(Listener { radio: self })
    }
}

impl<Spi, Irq, Delay> Listener<'_, Spi, Irq, Delay>
where
    Spi: SpiDevice,
    Irq: Wait,
    Delay: DelayNs,
{
    /// Waits for the next frame, and receives it into `buffer`.
    ///
    /// A damaged frame ends the call with [`Error::BadFrame`], as in
    /// [`Dw3110::receive`]. Call this again for the next one.
    pub async fn next<'b>(&mut self, buffer: &'b mut [u8]) -> Result<Frame<'b>, Spi, Irq> {
        self.next_until(buffer, pending())
            .await?
            .ok_or(Error::NoResponse)
    }

    /// Like [`next`](Self::next), but gives up when `stop` completes, and then returns
    /// `None`. You can call this again after that: the receiver stays on.
    pub async fn next_until<'b>(
        &mut self,
        buffer: &'b mut [u8],
        stop: impl Future<Output = ()>,
    ) -> Result<Option<Frame<'b>>, Spi, Irq> {
        let radio = &mut *self.radio;
        let mut stop = pin!(stop);
        loop {
            match radio.wait(None, stop.as_mut()).await? {
                Waited::Interrupt => {}
                _ => return Ok(None),
            }
            let events = radio.read_u32(regs::SYS_STATUS).await?;
            if events & status::RX_GOOD != 0 {
                break;
            }
            radio.listen_again().await?;
            // With an address, nobody can tell who a damaged frame was for.
            if radio.config.address.is_none() {
                return Err(Error::BadFrame(BadFrame::from_events(events)));
            }
        }
        let [ready] = radio.read(regs::RDB_STATUS).await?;
        let second = ready & rdb_status::RX_GOOD == 0;
        let shift = if second { 4 } else { 0 };
        // The payload can wait, but the chip keeps the rest only until the next frame.
        // It can also store the rest for each buffer (DB_DIAG), but in our tests
        // about 1 % of the long frames had a word there that belonged somewhere else.
        let length = radio.received_length().await?;
        let arrival = radio.read_arrival().await?;
        radio.listen_again().await?;

        let mut payload = buffer.get_mut(..length);
        if let Some(payload) = &mut payload {
            let buffer = regs::RX_BUFFERS[usize::from(second)];
            radio.read_into(buffer, payload).await?;
        }
        radio
            .write(regs::RDB_STATUS, &[rdb_status::ALL << shift])
            .await?;
        radio.command(Command::FreeBuffer).await?;

        let Some(payload) = payload else {
            return Err(Error::BufferTooSmall(length));
        };
        if ready >> shift & rdb_status::TIMESTAMP_DONE == 0 {
            return Err(Error::BadFrame(BadFrame::Timestamp));
        }
        let StsFrame {
            received_at,
            clock_offset,
            signal,
        } = arrival.map_err(Error::BadFrame)?;
        Ok(Some(Frame {
            payload,
            received_at,
            clock_offset,
            signal,
        }))
    }
}

impl<Spi, Irq, Delay> Dw3110<Spi, Irq, Delay>
where
    Spi: SpiDevice,
    Irq: Wait,
    Delay: DelayNs,
{
    /// Turns the receiver on again after a frame.
    async fn listen_again(&mut self) -> Result<(), Spi, Irq> {
        self.write(regs::SYS_STATUS, &status::CLEAR_ALL).await?;
        self.command(Command::Rx).await
    }
}
