# How to run

How to run and verify the repository. Read by `ns-sdlc-verify`.

The checks are in `.nightshift/check`. They need no board.

## Needs

- Rust stable from `rustup`, with `rustfmt` and `clippy`, and the module's target: `rustup target add thumbv7em-none-eabihf`. The checks install the older Rust versions that they build with.
- `jq`, for the checks.
- `libclang` and `arm-none-eabi-gcc` with newlib, for the Bluetooth examples. If `bindgen` does not find `libclang`, set `LIBCLANG_PATH` to the folder that holds it.
- [probe-rs](https://probe.rs) and a DWM3001CDK, connected by its J-Link USB connector, to run an example.

No account, key or `.env` file.

## Without a board

```sh
cargo test -p dw3110 -p uwb-session --target x86_64-unknown-linux-gnu
```

One test:

```sh
cargo test -p dw3110 --target x86_64-unknown-linux-gnu --test driver init_uses_the_factory_calibration
```

Without `--target` a test is built for the module and fails.

## Find the board

```sh
probe-rs list
```

Each DWM3001CDK shows as a J-Link, with `VID`, `PID` and `Serial`. Put them together as `<VID>:<PID>:<Serial>`:

```sh
PROBE=<VID>:<PID>:<Serial>
probe-rs read --chip nRF52833_xxAA --probe $PROBE b32 0x10000100 1
```

This writes nothing to the board, but may stop its program for a moment. `00052833` means that the chip is an nRF52833, the one in the module. Anything else is another board: leave it alone. Other boards have an nRF52833 too, so when you cannot tell, ask the owner which one it is.

`Device or resource busy` means that somebody else is using the board, often another session. `pgrep -af probe-rs` shows who. Wait until they are done or take another board. Never stop their process.

Always name the probe: with more than one connected, `probe-rs` asks which one to use, and nobody can answer that in a session.

## Run an example

Flashing overwrites the program on the board. At their first start the examples also write the chip's UICR, which makes the NFC and reset pins what the board needs. Only an erase of the whole chip undoes that, and you may not do one. Start with the one that sends nothing:

```sh
timeout -s INT 60 cargo run --release -p dwm3001cdk --features defmt --example uwb_id_blocking -- --probe $PROBE
```

It is ready when it logs `DW3110 found, device ID 0xdeca0302`, and the green LED D9 is on.

This one checks the radio as far as one board can. It sends short frames at the default power:

```sh
timeout -s INT 120 cargo run --release -p dwm3001c --features defmt --example uwb_self_test -- --probe $PROBE
```

It is ready when it logs `all checks passed`. A failed check stops it with a panic instead.

`README.md` says what the other examples do, and which ones need two boards.

## Stop it

An example never ends by itself: `probe-rs` goes on printing its log until Ctrl-C, or until `timeout` sends the same signal. `timeout` then exits with 124, which is no failure of the example. In a session or a script, send the log to a file, not through a pipe: with `| tail`, the signal ended the whole shell.

That stops only `probe-rs`, not the board: the program goes on running, and starts again after each reset or power-up. An example that sends, such as `uwb_tx`, therefore keeps sending. When you are done with one, always flash `uwb_id_blocking`, which sends nothing.

## Never

- Raise the transmit power, or run `transmit_carrier` or `repeat_frame` on a board. `AGENTS.md` says more.
- Erase the whole chip, or pass `--allow-erase-all`.
