# DWM3001 crates

Rust board support and a UWB driver for Qorvo's DWM3001C ultra-wideband module, for
[Embassy](https://embassy.dev).

- [`dw3110`](dw3110): an async driver for the DW3110 UWB transceiver. It does not depend on
  the other crates.
- [`dwm3001c`](dwm3001c): the DWM3001C module: its nRF52833, DW3110 UWB transceiver and
  LIS2DH12 accelerometer.
- [`dwm3001cdk`](dwm3001cdk): the DWM3001CDK development kit: LEDs, button, serial port and
  Raspberry Pi header, on top of the module.
- [`uwb-session`](uwb-session): FiRa-style ranging sessions: keys, messages and timing, for any
  radio. It does not depend on the other crates, and is an early version that is not on crates.io.

The board crates set up the buses and pins and contain no device drivers. The bus
types implement both the blocking `embedded-hal` traits and the async ones. The examples use
[`dw3110`](dw3110) for UWB,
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

The UWB examples belong to `dwm3001c` and run on any board with the module. This one checks
the radio as far as one board can:

```sh
cargo run --release -p dwm3001c --features defmt --example uwb_self_test
```

The others need two boards; pick each one's debug probe from `probe-rs list`:

```sh
cargo run --release -p dwm3001c --features defmt --example uwb_rx -- --probe <VID:PID:serial>
cargo run --release -p dwm3001c --features defmt --example uwb_tx -- --probe <VID:PID:serial>
```

`ranging_initiator` and `ranging_responder` go together in the same way, and both log the distance
between the boards. `secure_ranging_initiator` and `secure_ranging_responder` do the same, but
protected against attackers who try to make the distance look shorter; only the responder logs it.

`session_controller` and `session_controlee` measure the distance five times a second with
[`uwb-session`](uwb-session), and both log it.

`uwb_channel` logs the direct signal and the reflections in each frame from `uwb_tx`, for plotting.

`match_clocks` finds the crystal trim that makes a board's clock agree with that of the board that
runs `uwb_tx`.

With more boards, `several_boards_initiator` measures the distance to each of the others in turn.
Those run `several_boards_responder`, each built with its own address, such as `ADDRESS=3`.

If the distances are off by the same amount everywhere, for example because of a case, run
`calibrate_antenna_delay` on one board and `ranging_responder` on the other. It logs the antenna
delay to use.

The Bluetooth LE examples are a package of their own, and also need `libclang` to build:

```sh
cd dwm3001cdk/examples/ble
cargo run --release
```

With two boards, `secure_lock` and `secure_key` in that package pair over Bluetooth LE, share a
new secret, and then measure the distance securely with it:

```sh
cargo run --release --bin secure_lock
cargo run --release --bin secure_key
```

By default they link Nordic's proprietary Bluetooth controller, which has its own licence. The
feature `nimble` uses the open-source controller from
[Apache NimBLE](https://github.com/apache/mynewt-nimble) instead, through
[a fork of its Rust bindings](https://github.com/noahdgrant/apache-nimble-sys):

```sh
cargo run --release --no-default-features --features nimble
```

This is experimental. It takes about 80 kB more flash and 17 kB more RAM, and also needs
`arm-none-eabi-gcc` with newlib to build.

## Rust version

`dw3110` needs Rust 1.85 or later, and `uwb-session` 1.89. The board crates need 1.93, because of
`embassy-nrf`.

## Tests

The tests of the driver and of `uwb-session` run on your computer, those of the driver against a
simulated chip. The workspace builds for the module by default, so name your own target:

```sh
cargo test -p dw3110 -p uwb-session --target x86_64-unknown-linux-gnu
```

`scripts/check.sh` runs everything that CI checks. It also needs `jq`, `libclang` and
`arm-none-eabi-gcc`.

## Releasing

`dw3110`, `dwm3001c` and `dwm3001cdk` share one version.
[release-please](https://github.com/googleapis/release-please) keeps a release pull request open,
with the next version and the changelog, from the
[Conventional Commits](https://www.conventionalcommits.org) on `main`. Merging it tags the
release and publishes those three to crates.io. `uwb-session` is not released yet.

## License

[MIT](LICENSE)
