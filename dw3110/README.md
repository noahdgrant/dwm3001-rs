# dw3110

An async driver for the Qorvo DW3110 ultra-wideband transceiver, the radio in the
DWM3001C module. It works with any async `embedded-hal` implementation and never
busy-waits: the chip's interrupt line wakes it.

It can:

- send and receive frames, with timestamps in steps of about 15 ps
- start sending or receiving at an exact time
- send a frame and receive the answer straight away
- send only if no other board starts to send
- receive one frame while the processor still reads the one before
- stop listening early when no answer starts
- acknowledge frames, without the processor, and wait for an acknowledgement
- turn the timestamps into a distance
- tell you how long a frame takes, to choose reply times and timeouts
- tell you how strongly each frame came in
- read the channel impulse response, which shows the direct signal and its reflections
- protect receive times from attackers with a scrambled timestamp sequence (STS)
- send and receive frames that are only an STS, without data (SP3), next to data frames with an
  STS or without
- ignore frames for other boards, without waking the processor, by their 16-bit or 64-bit
  address and their type
- measure its temperature, and calibrate again when that changed a lot
- measure its supply voltage, to watch a battery
- trim its crystal, to match the clock of another board
- change its settings without a reset, also the channel
- use its GPIO pins, also to show on LEDs what the radio does
- keep transmitting, for tests in a lab
- encrypt and decrypt frames (AES-128 in CCM* mode, as in IEEE 802.15.4)
- protect the SPI bus with a checksum, if it is long or noisy
- read and write any register, for what this driver does not support
- put the chip to sleep and wake it, which takes about 3 ms
- let the chip wake itself after a set time, or sleep right after it sent a frame
- use less power while it waits for a frame

It uses the factory calibration that is stored in the chip, including the transmit
power and antenna delays that Qorvo measured for each DWM3001C.

It does not support angle of arrival (PDoA), or longer keys and GCM mode in the chip's AES
engine.

## Example

```rust,no_run
# use embedded_hal_async::{delay::DelayNs, digital::Wait, spi::SpiDevice};
# async fn example(spi: impl SpiDevice, irq: impl Wait, delay: impl DelayNs) {
use dw3110::{Config, Dw3110, Start};

// Reset the chip through its reset line first.
let mut radio = Dw3110::new(spi, irq, delay);
radio.init(Config::default()).await.unwrap();

let sent_at = radio.transmit(b"hello", Start::Now).await.unwrap();

let mut buffer = [0; 125];
match radio.receive(&mut buffer, Start::Now, None).await {
    Ok(frame) => { /* use frame.payload and frame.received_at */ }
    Err(dw3110::Error::BadFrame(_)) => { /* noise or a damaged frame: try again */ }
    Err(error) => panic!("{error}"),
}
# }
```

The SPI clock can be up to 38 MHz.

## Secure ranging

Normally the chip takes the receive time from the preamble, a pattern that everybody
knows. An attacker can send the same pattern slightly early, which makes a board look
closer than it is. With `Config::sts`, every frame also carries a scrambled timestamp
sequence that depends on a secret key, and the receive time comes from that. A frame
with the wrong sequence, or one that is too weak to trust, gives
`BadFrame::Sts` instead of a time.

```rust,no_run
# use embedded_hal_async::{delay::DelayNs, digital::Wait, spi::SpiDevice};
# async fn example<S: SpiDevice, I: Wait, D: DelayNs>(
#     mut radio: dw3110::Dw3110<S, I, D>, key: [u8; 16], nonce: u128,
# ) -> Result<(), dw3110::Error<S::Error, I::Error>> {
use dw3110::{Config, Start, StsLength};

let config = Config {
    sts: Some(StsLength::Units64),
    ..Config::default()
};
radio.init(config).await?;
radio.set_sts(&key, nonce).await?;
radio.transmit(b"hello", Start::Now).await?;
# Ok(())
# }
```

The STS only protects *when* a frame arrives. For a distance that you can rely on, for
example to open a lock, your application also has to:

- **Share the key** between the boards without anyone else learning it.
- **Never use a nonce twice** with the same key, also not after a reset.
- **Authenticate what the frames say.** Ranging sends times from one board to the
  other, and an attacker could change them.
- **Use `ranging::double_sided`.** `single_sided` relies on the clock offset, which the
  STS does not protect.
- **Want several measurements that agree.** The STS makes a false, short distance
  unlikely, not impossible.

The `secure_ranging_initiator` and `secure_ranging_responder` examples of the
[`dwm3001c`](https://github.com/noahdgrant/dwm3001c-rs/tree/main/dwm3001c/examples)
crate show how to do the middle three.

## Dropping a call

Do not drop a call to this driver before it finishes, for example by putting it in
a `select` or a software timeout. The driver itself recovers, but many HALs do not
when an SPI transfer is dropped halfway. With `embassy-nrf`, the transfer keeps
writing to memory that is no longer yours.

Use the `timeout` of `receive`, or `receive_until`, which stops when a future that
you choose finishes. Both only stop between SPI transfers.
