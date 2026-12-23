# dwm3001c

Board support crate for the [Qorvo DWM3001C](https://www.qorvo.com/products/p/DWM3001C)
ultra-wideband module, built on [Embassy](https://embassy.dev).

The module has an nRF52833, a DW3110 UWB transceiver and an LIS2DH12 accelerometer. This
crate knows how they are wired together, and names everything else after the datasheet. For
the DWM3001CDK development kit, use `dwm3001cdk`, which builds on this crate.

```rust,ignore
bind_interrupts!(struct Irqs {
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
});

let module = Dwm3001c::new(dwm3001c::config());
let mut uwb = module.uwb.into_uwb(Irqs, Frequency::M32);
uwb.reset.reset().await;
let mut radio = Dw3110::new(uwb.spi, uwb.irq, Delay);
radio.init(dw3110::Config::default()).await?;
```

`Dw3110` is from the [`dw3110`](https://github.com/noahdgrant/dwm3001c-rs/tree/main/dw3110)
crate. Other drivers work too: `uwb.spi` is an ordinary `embedded-hal` SPI device, both
blocking and async.

## Internal wiring

| Device   | Signal | nRF52833 | Notes                                    |
| -------- | ------ | -------- | ---------------------------------------- |
| DW3110   | SCK    | P0.03    | SPIM3                                    |
| DW3110   | MOSI   | P0.08    |                                          |
| DW3110   | MISO   | P0.29    |                                          |
| DW3110   | CS     | P1.06    | Active low                               |
| DW3110   | IRQ    | P1.02    | Active high                              |
| DW3110   | RSTn   | P0.25    | Active low; never driven high            |
| DW3110   | WAKEUP | none     | Tied to ground; wake through chip select |
| LIS2DH12 | SDA    | P0.24    | TWISPI0, address 0x19; also pad 14       |
| LIS2DH12 | SCL    | P1.04    | Also pad 15                              |
| LIS2DH12 | INT1   | P0.16    |                                          |
| Crystal  |        | P0.00/01 | 32.768 kHz                               |

This comes from Qorvo's DWM3001C data sheet (Rev F) and module schematic (DWM3001C-100
Rev B).

## Features

- `memory-x` (default): provides a `memory.x` that gives the application all of the flash
  and RAM. Turn it off to bring your own, for example with a bootloader.
- `nfc-pins-as-gpio` (default): makes P0.09 and P0.10 GPIOs. This programs the chip's
  UICR, which only a full erase undoes.
- `defmt`: `defmt` logging in the dependencies.

RTC1 is Embassy's time driver, so it is not available to the application.
