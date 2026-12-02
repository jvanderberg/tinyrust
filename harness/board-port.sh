#!/usr/bin/env bash
# board-port.sh: the board's tinyrust, built against this tree.
#
# The board port (its Sys on raw system calls, allocator, entry and the
# ATRANS v3 link script) is the crate tinyrust-board/ in rp2350-native-linux
# (RP2350_LINUX, default: this tree's parent directory). It is copied to
# target/board-port/ with its tinyrust dependency pointed here, and built
# into target/thumbv7m-none-eabi/release/tinyrust.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(dirname "$H")
REPO=${RP2350_LINUX:-$(dirname "$R")}
P=$REPO/tinyrust-board
dep='tinyrust = { path = "../tinyrust"'
if [[ ! -f $P/Cargo.toml ]]; then
	echo "board-port: no $P/Cargo.toml (RP2350_LINUX=a checkout of rp2350-native-linux)" >&2
	exit 2
fi
grep -qF "$dep" "$P/Cargo.toml" || { echo "board-port: $P/Cargo.toml has no line starting '$dep'" >&2; exit 2; }
W=$R/target/board-port
rm -rf "$W"
mkdir -p "$W"
(cd "$P" && tar cf - --exclude ./target .) | (cd "$W" && tar xf -)
awk -v r="$R" -v d="$dep" 'index($0, d) == 1 { sub(/path = "\.\.\/tinyrust"/, "path = \"" r "\"") } { print }' "$P/Cargo.toml" > "$W/Cargo.toml"
rustup target list --installed | grep -qx thumbv7m-none-eabi || rustup target add thumbv7m-none-eabi
# (target/board-port is under this tree: its .cargo/config.toml, the
# rustc-remap.sh wrapper, applies, so sizes compare with any checkout;
# RP2350_LINUX: where the port's build.rs finds the target spec)
(cd "$W" && RP2350_LINUX=$REPO cargo build --release --quiet --target thumbv7m-none-eabi --target-dir "$R/target" --bin tinyrust)
