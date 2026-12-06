#!/usr/bin/env bash
# build.sh: build tinyrust for the host and/or rp2350-native-linux
# (rustup's pinned toolchain; the containers have no Rust).
#   target/release/tinyrust                     the host cross compiler
#   target/thumbv7m-none-eabi/release/tinyrust  the rp2350-native-linux ATRANS v3
#                                               binary (unstripped, for
#                                               check-atrans.py), built via
#                                               harness/board-port.sh
# Prints the RP2350 Linux binary's text size against the 768 KiB budget and,
# when arm-none-eabi-objdump and -readelf are available (or OBJDUMP/READELF),
# runs atrans/check-atrans.py on it.
#   build.sh [--rp2350-linux|--host]   (--board is an alias for --rp2350-linux)
# Every cargo build of tinyrust runs rustc through rustc-remap.sh
# (.cargo/config.toml): std's source paths stay /rustc/COMMIT whether or not
# rust-src is installed, so sizes compare across machines.
set -euo pipefail
cd "$(dirname "$0")"
what=${1:-all}
case "$what" in
  all|--rp2350-linux|--board|--host) ;;
  *) echo "usage: build.sh [--rp2350-linux|--host]" >&2; exit 2 ;;
esac
if [[ $what != --host ]]; then
  # the port builds tinyrust's library `small`: the LIR only (Cargo.toml)
  harness/board-port.sh
  B=target/thumbv7m-none-eabi/release/tinyrust
  OBJDUMP=${OBJDUMP:-$(command -v arm-none-eabi-objdump || true)}
  READELF=${READELF:-$(command -v arm-none-eabi-readelf || true)}
  # text and rodata: what the shared text block holds
  if [[ -n $READELF ]]; then
    text=$(( $("$READELF" -lW "$B" | awk '$1 == "LOAD" && $7 == "R" && $8 == "E" { print $5 }') ))
    echo "tinyrust: text segment $text bytes ($((text / 1024)) KiB of the 768 KiB budget)"
  fi
  if [[ -n $OBJDUMP && -n $READELF ]]; then
    CA=${RP2350_LINUX:-..}/atrans/check-atrans.py
    if [ -f "$CA" ]; then
      OBJDUMP=$OBJDUMP READELF=$READELF python3 "$CA" "$B"
    else
      echo "tinyrust: no $CA: the ATRANS check is skipped (RP2350_LINUX=a checkout of rp2350-native-linux)" >&2
    fi
  else
    echo "tinyrust: no arm-none-eabi-objdump/readelf: check-atrans.py skipped" >&2
  fi
fi
if [[ $what != --rp2350-linux && $what != --board ]]; then
  cargo build --release --locked --bin tinyrust
fi
