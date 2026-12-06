#!/usr/bin/env bash
# bootstrap.sh: 3-stage self-hosting bootstrap of tinyrust.
#
#   Stage 0: host rustc builds target/release/tinyrust
#   Stage 1: Stage 0 compiles src/selfhost.rs -> stage1.o -> stage1 (Thumb-2 ELF)
#   Stage 2: armrun/qemu-arm stage1 compiles src/selfhost.rs -> stage2.o
#   Verify:  stage1.o == stage2.o (byte-for-byte identical), stage1 compiles
#            hello.rs, and -Z spawn works.
#
# Uses NATIVE_WORK (default ~/.cache/rp2350-native-work) for armv7m-tcc and
# armrun when present; otherwise falls back to harness/lld-link.sh (or
# TINYRUST_LINK_CMD) and qemu-arm (or TINYRUST_EXEC=qemu-arm).
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(dirname "$H")
NW=${NATIVE_WORK:-$HOME/.cache/rp2350-native-work}
XB=${XB:-$NW/tcc-cross-board}
OUT=$R/target/selfhost
LIB=$OUT/lib
TINYRUST_EXEC=${TINYRUST_EXEC:-}
TINYRUST_LINK_CMD=${TINYRUST_LINK_CMD:-}

if [[ -z $TINYRUST_LINK_CMD && ! -x $XB/armv7m-tcc ]]; then
    TINYRUST_LINK_CMD=$H/lld-link.sh
fi
if [[ -n $TINYRUST_LINK_CMD ]]; then
    [[ -x $TINYRUST_LINK_CMD ]] || { echo "bootstrap: missing linker $TINYRUST_LINK_CMD" >&2; exit 2; }
else
    [[ -x $XB/armv7m-tcc ]] || { echo "bootstrap: missing $XB/armv7m-tcc (run harness/native-setup.sh)" >&2; exit 2; }
fi

if [[ -z $TINYRUST_EXEC ]]; then
    if [[ -n ${ARMRUN:-} ]] || pkg-config --exists unicorn 2>/dev/null; then
        TINYRUST_EXEC=armrun
    elif command -v qemu-arm >/dev/null 2>&1; then
        TINYRUST_EXEC=qemu-arm
    else
        echo "bootstrap: need armrun (Unicorn) or qemu-arm" >&2
        exit 2
    fi
fi

if [[ $TINYRUST_EXEC == qemu-arm ]]; then
    command -v qemu-arm >/dev/null 2>&1 || { echo "bootstrap: missing qemu-arm" >&2; exit 2; }
elif [[ -z ${ARMRUN:-} ]]; then
    A=$H/armrun/armrun.c
    ARMRUN=$NW/bin/armrun-$(shasum "$A" | cut -c1-12)
    if [[ ! -x $ARMRUN ]]; then
        mkdir -p "$NW/bin"
        cc -O2 -Wall -o "$ARMRUN.$$" "$A" $(pkg-config --cflags --libs unicorn) && mv -f "$ARMRUN.$$" "$ARMRUN"
    fi
fi

link_elf() {
    local out=$1
    shift
    if [[ -n $TINYRUST_LINK_CMD ]]; then
        "$TINYRUST_LINK_CMD" -o "$out" "$@"
    else
        "$XB/armv7m-tcc" -B"$XB/B" -o "$out" "$@"
    fi
}

run_arm() {
    local to=$1
    shift
    if [[ $TINYRUST_EXEC == qemu-arm ]]; then
        if [[ $to -gt 0 ]]; then
            timeout "$to" qemu-arm "$@"
        else
            qemu-arm "$@"
        fi
    else
        if [[ $to -gt 0 ]]; then
            "$ARMRUN" -t "$to" "$@"
        else
            "$ARMRUN" "$@"
        fi
    fi
}

mkdir -p "$LIB" "$OUT/rt"

echo "==> Building Stage 0 (host tinyrust)..."
(cd "$R" && cargo build --release --locked --bin tinyrust)
STAGE0=$R/target/release/tinyrust

# Sync src/meta/build_id.rs with Stage 0's BUILD_ID (build.rs excludes build_id.rs from its hash).
VER=$("$STAGE0" --version)
BID=$(echo "$VER" | sed -n 's/.*build \([0-9a-f]\{16\}\)).*/\1/p')
[[ -n $BID ]] || { echo "bootstrap: could not parse BUILD_ID from: $VER" >&2; exit 2; }
TMP_BID="$OUT/build_id.rs.tmp"
cat > "$TMP_BID" <<EOF
//! Build identity used when compiling tinyrust with tinyrust (\`--cfg tinyrust\`),
//! kept in sync with Stage 0's \`build.rs\` hash by \`harness/bootstrap.sh\`.

pub const BUILD_ID: u64 = 0x${BID};
pub const STD_ID_SYMBOL: &str = "rs_std_${BID}";
pub const VERSION: &str = "${VER}";
EOF
if ! cmp -s "$TMP_BID" "$R/src/meta/build_id.rs" 2>/dev/null; then
    mv -f "$TMP_BID" "$R/src/meta/build_id.rs"
else
    rm -f "$TMP_BID"
fi

echo "==> Building std.rmeta, libstd.a, and librsrt.a (build $BID)..."
"$STAGE0" -Z build-std -o "$LIB"
sh "$R/runtime/build.sh" native "$OUT/rt"
cp "$OUT/rt/librsrt.a" "$LIB/librsrt.a"

echo "==> Stage 1: Stage 0 compiling src/selfhost.rs -> stage1.o..."
TINYRUST_LIB=$LIB "$STAGE0" -Z time-passes --cfg tinyrust --cfg 'feature="small"' -c "$R/src/selfhost.rs" -o "$OUT/stage1.o"

echo "==> Linking stage1..."
link_elf "$OUT/stage1" "$OUT/stage1.o" "$LIB/libstd.a" "$LIB/librsrt.a"
ls -lh "$OUT/stage1.o" "$OUT/stage1"

echo "==> Smoke testing stage1 under $TINYRUST_EXEC..."
run_arm 60 "$OUT/stage1" --version
SPAWN_OUT=$(run_arm 60 "$OUT/stage1" -Z spawn -- /bin/echo spawn-ok)
[[ "$SPAWN_OUT" == *"spawn-ok"* ]] || { echo "bootstrap: unexpected spawn output: $SPAWN_OUT" >&2; exit 1; }
TINYRUST_LIB=$LIB run_arm 120 "$OUT/stage1" -c "$R/tests/run-pass/hello.rs" -o "$OUT/hello.o"
link_elf "$OUT/hello" "$OUT/hello.o" "$LIB/libstd.a" "$LIB/librsrt.a"
HELLO_OUT=$(run_arm 60 "$OUT/hello")
echo "stage1 hello.rs output: $HELLO_OUT"
[[ "$HELLO_OUT" == "Hello, world!" ]] || { echo "bootstrap: unexpected hello output: $HELLO_OUT" >&2; exit 1; }

echo "==> Stage 2: $TINYRUST_EXEC stage1 compiling src/selfhost.rs -> stage2.o..."
STAGE2_TIMEOUT=${STAGE2_TIMEOUT:-1800}
TINYRUST_LIB=$LIB run_arm "$STAGE2_TIMEOUT" "$OUT/stage1" -Z time-passes --cfg tinyrust --cfg 'feature="small"' -c "$R/src/selfhost.rs" -o "$OUT/stage2.o"
ls -lh "$OUT/stage2.o"

echo "==> Comparing stage1.o and stage2.o..."
if cmp -s "$OUT/stage1.o" "$OUT/stage2.o"; then
    echo "SUCCESS: stage1.o and stage2.o are BYTE-FOR-BYTE IDENTICAL!"
else
    echo "MISMATCH: stage1.o and stage2.o differ!" >&2
    cmp "$OUT/stage1.o" "$OUT/stage2.o" || true
    exit 1
fi
