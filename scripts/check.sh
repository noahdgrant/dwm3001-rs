#!/usr/bin/env bash
# The checks of a change. CI runs this script too.
#
#   scripts/check.sh             everything
#   scripts/check.sh workspace   the crates and their examples
#   scripts/check.sh ble         the Bluetooth examples, a workspace of their own
#
# It only builds, lints and tests on this computer, and never uses a board.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTDOCFLAGS="-D warnings"

module=thumbv7em-none-eabihf
host=$(rustc -vV | sed -n 's/^host: //p')

run() {
  echo "+ $*" >&2
  "$@"
}

# Fails when crate $1 depends on a crate whose name matches $2.
independent() {
  local tree
  tree=$(cargo tree --locked -p "$1" --all-features --target all --edges normal,build,dev --prefix none)
  if grep -E "^($2)" <<<"$tree"; then
    echo "error: $1 must work without the crates above." >&2
    return 1
  fi
}

workspace() {
  run cargo fmt --all --check
  independent dw3110 'dwm3001'
  independent uwb-session 'dwm3001|dw3110'
  # Not --all-targets: there is no test harness for the module.
  run cargo clippy --locked --workspace --lib --examples -- -D warnings
  run cargo clippy --locked --workspace --lib --examples --all-features -- -D warnings
  run cargo clippy --locked -p dw3110 -p uwb-session --all-targets --all-features --target "$host" -- -D warnings
  run cargo test --locked -p dw3110 -p uwb-session --target "$host"
  run cargo build --locked --release --workspace --examples
  # For boards that bring their own memory.x.
  run cargo build --locked -p dwm3001c --no-default-features
  run cargo build --locked -p dwm3001cdk --no-default-features
  run cargo doc --locked --workspace --no-deps --all-features
  # Without --allow-dirty it refuses a change that is not committed yet.
  run cargo package --locked --workspace --allow-dirty

  # Each crate builds with its rust-version.
  local crates crate version
  crates=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[] | "\(.name) \(.rust_version // error("no rust-version"))"')
  while read -r crate version; do
    if ! cargo "+$version" --version >/dev/null 2>&1; then
      run rustup toolchain install "$version" --profile minimal
    fi
    run rustup target add --toolchain "$version" "$module"
    run cargo "+$version" check --locked -p "$crate" --all-features
  done <<<"$crates"
}

ble() {
  cd dwm3001cdk/examples/ble
  run cargo fmt --check
  run cargo clippy --locked -- -D warnings
  run cargo build --locked --release
  run cargo clippy --locked --no-default-features --features nimble -- -D warnings
  run cargo build --locked --release --no-default-features --features nimble
}

case "${1-all}" in
  workspace) workspace ;;
  ble) ble ;;
  all)
    workspace
    ble
    ;;
  *)
    echo "usage: $0 [workspace|ble]" >&2
    exit 2
    ;;
esac
