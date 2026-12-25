# Stack

What the repository is built with. Read by `ns-design-doc`.

- **Language**: Rust, stable, edition 2024, `no_std`. Each crate names its own oldest Rust version in its `Cargo.toml`, and the checks build with it.
- **Target**: `thumbv7em-none-eabihf`, for the module's nRF52833. `.cargo/config.toml` makes it the default, so a test on the computer has to name the computer's own target.
- **Framework**: Embassy.
- **Logs and flashing**: `defmt` over RTT, with `probe-rs`.
- **Bluetooth**: TrouBLE, on Nordic's closed controller or on Apache NimBLE.
- **Releases**: release-please and GitHub Actions.

| Crate | Holds | Tests on the computer |
| --- | --- | --- |
| `dw3110` | The radio driver. Depends on no other crate here | `dw3110/tests/`, against a simulated chip |
| `uwb-session` | Ranging sessions: keys, messages and timing, without I/O. Depends on no other crate here, and is not published | `uwb-session/src/tests.rs`, with a simulator |
| `dwm3001c` | The module: buses and pins. Its examples run on any board with the module | none |
| `dwm3001cdk` | The dev kit, on top of `dwm3001c` | none |
| `dwm3001cdk/examples/ble` | The Bluetooth examples, a workspace with its own `Cargo.lock` | none |

`uwb-session/PROTOCOL.md` describes the protocol of the sessions.
