#!/usr/bin/env bash
# lld-link.sh -o OUT INPUTS...: link 32-bit Thumb-2 Linux static ELFs using
# rust-lld, rustc's self-contained armv7-unknown-linux-musleabi crt/libc, and
# arm-none-eabi-gcc's soft-float libgcc.a. Used in CI (and on hosts without
# armv7m-tcc).
set -euo pipefail

OUT=""
INPUTS=()
while [[ $# -gt 0 ]]; do
    case "$1" in
    -o)
        OUT=$2
        shift 2
        ;;
    -g)
        shift
        ;;
    *)
        INPUTS+=("$1")
        shift
        ;;
    esac
done

[[ -n $OUT ]] || {
    echo "lld-link.sh: missing -o OUT" >&2
    exit 2
}

SYS=$(rustc --print sysroot)
SC="$SYS/lib/rustlib/armv7-unknown-linux-musleabi/lib/self-contained"
[[ -f "$SC/libc.a" ]] || {
    echo "lld-link.sh: missing $SC/libc.a (run: rustup target add armv7-unknown-linux-musleabi)" >&2
    exit 2
}
LLD=$(find "$SYS/lib/rustlib" -maxdepth 3 -name rust-lld -type f | head -n1)
[[ -x "$LLD" ]] || {
    echo "lld-link.sh: missing rust-lld under $SYS" >&2
    exit 2
}
LIBGCC=$(${NATIVE_GCC:-arm-none-eabi-gcc} -mcpu=cortex-m4 -mthumb -mfloat-abi=soft -print-libgcc-file-name)
[[ -f "$LIBGCC" ]] || {
    echo "lld-link.sh: missing libgcc.a ($LIBGCC)" >&2
    exit 2
}

exec "$LLD" -flavor gnu -static -o "$OUT" \
    "$SC/crt1.o" "$SC/crti.o" \
    "${INPUTS[@]}" \
    "$SC/libc.a" "$LIBGCC" "$SC/crtn.o"
