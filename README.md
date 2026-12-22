# DWM3001 board support crates

Rust board support for Qorvo's DWM3001C ultra-wideband module, on
[Embassy](https://embassy.dev).

- [`dwm3001c`](dwm3001c): the DWM3001C module: its nRF52833, DW3110 UWB transceiver and
  LIS2DH12 accelerometer.
- [`dwm3001cdk`](dwm3001cdk): the DWM3001CDK development kit: LEDs, button, serial port and
  Raspberry Pi header, on top of the module.

The crates set up the buses and pins and leave the device drivers to other crates. The bus
types implement both the blocking `embedded-hal` traits and the async ones. The examples use
[`dw3000-ng`](https://crates.io/crates/dw3000-ng) for UWB,
[`lis2dh12`](https://crates.io/crates/lis2dh12) for the accelerometer, and
[TrouBLE](https://github.com/embassy-rs/trouble) for Bluetooth LE.

## Running the examples

You need the `thumbv7em-none-eabihf` target (`rustup target add thumbv7em-none-eabihf`),
[probe-rs](https://probe.rs), and a DWM3001CDK connected by its J-Link USB connector.

```sh
cargo run --release -p dwm3001cdk --features defmt --example uwb_id_blocking
```

| Example           | What it does                                                    |
| ----------------- | --------------------------------------------------------------- |
| `uwb_id_blocking` | Reads the DW3110's ID with blocking SPI. Start with this one.   |
| `blinky`          | Blinks an LED and follows the button                            |
| `uart_echo`       | Echoes the J-Link's serial port                                 |
| `accelerometer`   | Logs the acceleration on the sensor's interrupt                 |

The UWB examples belong to `dwm3001c` and run on any board with the module. They need two
boards; pick each one's debug probe from `probe-rs list`:

```sh
cargo run --release -p dwm3001c --features defmt --example uwb_rx -- --probe <VID:PID:serial>
cargo run --release -p dwm3001c --features defmt --example uwb_tx -- --probe <VID:PID:serial>
```

The Bluetooth LE example is a package of its own, and also needs `libclang` to build:

```sh
cd examples-ble
cargo run --release
```

It links Nordic's proprietary Bluetooth controller, which has its own licence.

## License

[MIT](LICENSE)
