# DWM3001C crates

`README.md` lists the crates and how to run the examples.

## Checks

CI (`.github/workflows/ci.yml`) runs all of these, and more:

- `cargo fmt --all --check`
- `cargo clippy --workspace --lib --examples --all-features -- -D warnings`. Not `--all-targets`: there is no test harness for the module.
- `cargo test -p dw3110 --target x86_64-unknown-linux-gnu`. The workspace builds for the module by default, so name the host.
- `cargo build --release --workspace --examples`

`dwm3001cdk/examples/ble` is a workspace of its own. Run its checks from its folder.

## Commits and pull requests

- Every pull request closes an issue: open one first, and put `Closes #N` in the body. The `Closes an issue` check fails without it.
- Titles are [Conventional Commits](https://www.conventionalcommits.org): `type(scope): summary`, with `!` after the type or scope for a breaking change. Pull requests are squash-merged, so the title is the commit on `main`. The `Conventional Commit title` check fails any other title.
- release-please reads the commits on `main` and keeps a release pull request open. Merging it publishes all three crates to crates.io, which cannot be undone, so only merge it when the owner says so. Never change versions or `CHANGELOG.md` by hand.

## Rules

- `dw3110` depends on neither board crate.
- Never copy code from Qorvo's C driver or from `libdeca`: their licences do not allow it here. Looking up a register or a value is fine. Prefer the DW3000 User Manual.
- Never drop a driver call halfway, for example in a `select`: see "Dropping a call" in `dw3110/README.md`.

## Hardware

- Simulated tests cannot show that the radio works. Test a change to the driver with `uwb_self_test` on a board, and a change to receiving or timing with `ranging_initiator` and `ranging_responder` on two. Say in the pull request what ran on hardware and what did not.
- Before the first write to a board, save its flash and UICR.
- The default features program the UICR, to use the NFC pins as GPIOs. Only a full erase undoes that. On a board that is not a DWM3001CDK, build with `--no-default-features --features memory-x,defmt`.
- For ranging results, fix both boards in place with a clear line of sight. A hand near the antenna adds up to a metre.
