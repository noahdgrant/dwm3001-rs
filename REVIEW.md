# Review

What a review of a change here must know. Read by `ns-sdlc-review`, by the risk classifier that says whether a person must look at a change before it merges, and by Claude Code's `/code-review`.

## What this is

These are Rust crates for Qorvo's DWM3001C ultra-wideband module: a radio driver, two board crates and ranging sessions. Developers build them into firmware for their own devices. A change reaches them when the owner merges the release pull request, which publishes to crates.io.

## Where the risks are

- **Transmit power**: the setting in `dw3110/src/config.rs`, what `dw3110/src/lib.rs` writes to the radio, and the registers in `dw3110/src/regs.rs`. Too much power breaks radio regulations, and nobody notices without a spectrum analyser. The default stays the value the module's maker stored in the chip. An example that sends more often, or for longer, is a risk too.
- **Keys and encryption**: `dw3110/src/aes.rs`, the STS key in `dw3110/src/lib.rs`, `uwb-session/src/` and the secure examples. Look for a key, a nonce or an STS that is used twice, a check of a tag that can be skipped, a secret in a log, and a claim of security that the code does not keep.
- **Distances that are wrong but look right**: times, antenna delays, clock offsets, and arithmetic that wraps around.
- **The chip's state**: what a cancelled future, an error halfway, sleep or a reset leaves behind.
- **What only a board shows**: the tests run against a simulated chip, which knows only what its author knew. A change to registers, timing or pins that says "not tested on a board" is a finding.
- **The release**: the workflows, the release-please settings, and `publish` and `exclude` in each `Cargo.toml`.

## What is costly to fix

A published version, which stays on crates.io for ever, and the public API, on which other people's firmware depends. Firmware is often hard to update, so a wrong distance, a leaked key or too much power can stay in devices for years. The board crates' default feature `nfc-pins-as-gpio` programs the chip's UICR, which only a full erase undoes.

A doc, a test, an example's log or a compile error is cheap: the next release fixes it.

## What failure means here

A device reports a wrong distance as a good one, accepts a distance from an attacker, sends more power than it may, or stops answering until somebody resets it.

A change fails here when it breaks something that works today, loses or leaks data, or cannot be undone.

## Evidence

Every finding names a file and a line, or the log from a board that shows it, and says what goes wrong there.

## What to skip

- Style, and anything else `.nightshift/check` already fails on.
- The contents of generated files, but not one that is stale or edited by hand.

## Nits

At most five, after everything else.
