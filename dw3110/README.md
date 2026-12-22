# dw3110

An async driver for the Qorvo DW3110 ultra-wideband transceiver, the radio in the
DWM3001C module. It works with any async `embedded-hal` implementation and never
busy-waits: the chip's interrupt line wakes it.

It can:

- send and receive frames, with timestamps in steps of about 15 ps
- start sending or receiving at an exact time
- send a frame and receive the answer straight away
- turn the timestamps into a distance
- put the chip to sleep and wake it

It uses the factory calibration that is stored in the chip, including the transmit
power and antenna delays that Qorvo measured for each DWM3001C.

It does not support secure timestamps (STS), angle of arrival (PDoA), frame
filtering, or the chip's AES engine.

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

## Dropping a call

Do not drop a call to this driver before it finishes, for example by putting it in
a `select` or a software timeout. The driver itself recovers, but many HALs do not
when an SPI transfer is dropped halfway. With `embassy-nrf`, the transfer keeps
writing to memory that is no longer yours.

Use the `timeout` of `receive`, or `receive_until`, which stops when a future that
you choose finishes. Both only stop between SPI transfers.
