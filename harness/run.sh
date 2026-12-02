#!/usr/bin/env bash
# run.sh: the differential harness (plan section 8), from the host.
#
#   harness/run.sh [run-pass|borrowck|all] [--bless] [--milestone M1] [--regalloc=off] [--only NAME...]
#
# --regalloc=off compiles the candidates with -Z regalloc=off (every local
# in a frame slot: lowering v0, the reference), so both code generation
# paths stay covered; the default is the LIR (virtual registers). TINYRUST_FLAGS
# adds other tinyrust options.
#
# run-pass (tests/run-pass/):
#   1. the oracle: host rustc (the pinned toolchain, rust-toolchain.toml) for
#      armv7-unknown-linux-musleabi, a 32-bit Arm target so that usize and
#      overflow match the board's; static, linked by rust-lld with musl's
#      self-contained crt and libc; edition 2021 (a "//@ edition: 2024"
#      line changes it, for both compilers), -C overflow-checks=on,
#      panic=unwind (a panic in main exits 101, as tinyrust's runtime does)
#   2. the candidate: tinyrust-host --emit=obj makes NAME.o (until it can, the
#      test is skipped: tinyrust says "not implemented"). CANDIDATE=CMD runs CMD
#      instead; harness/stub/candidate.sh tests this path before tinyrust can.
#   3. in the rp2350-native-tcc image (tcc/run-host.sh, or plain docker when
#      tcc/tinycc isn't there: linking needs nothing from it), or on the
#      on the host (native.sh: armrun for qemu-arm, the cross tcc built for
#      the host), the default once native-setup.sh has built them
#      (runner.sh; TINYRUST_RUNNER=docker|native chooses):
#      in-container.sh runs the oracle under qemu-arm, links each NAME.o with
#      the cross tcc and librsrt.a (RSRT, a path under the repository;
#      default runtime/librsrt.a, or with the native runner, when that
#      is stale, runtime/build-native's: runner.sh) and runs it under qemu-arm
#   4. compare.py: stdout (floats as values), the status class and the panic
#      location, against NAME.stdout and NAME.outcome, which --bless writes
#      from the oracle
# borrowck (tests/borrowck/): rustc --emit=metadata and tinyrust-host
#   --emit=metadata on the host, accept/reject and error codes against
#   each test's "//@ expect:" line.
#
# The work directory is target/harness (ignored by git: run-pass in
# run-ID/ there, borrowck in borrowck/); the container's
# scratch is /work/rsc-infra-run in the rp2350-native-work volume.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(dirname "$H")
REPO=${RP2350_LINUX:-$(dirname "$R")}
OUT=$R/target/harness
TC=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$R/rust-toolchain.toml")
T=armv7-unknown-linux-musleabi
JOBS=${JOBS:-$( (sysctl -n hw.ncpu || nproc) 2>/dev/null || echo 4)}
. "$H/runner.sh"
RSRT=${RSRT:-$(tinyrust_rsrt "$R")}

mode=all
args=()
if [[ $# -gt 0 && $1 != -* ]]; then mode=$1; shift; fi
args=()
TINYRUST_FLAGS=${TINYRUST_FLAGS:-}
for a in "$@"; do
	case $a in
	--regalloc=*) TINYRUST_FLAGS="$TINYRUST_FLAGS -Z regalloc=${a#--regalloc=}" ;;
	*) args+=("$a") ;;
	esac
done
only=()
for ((i = 0; i < ${#args[@]}; i++)); do
	if [[ ${args[i]} == --only ]]; then only=("${args[@]:i+1}"); break; fi
done
selected() {	# selected DIR: the test names, all or --only's
	if [[ ${#only[@]} -gt 0 ]]; then printf '%s\n' "${only[@]}"; else
		for f in "$1"/*.rs; do basename "$f" .rs; done; fi
}

rustup target list --installed --toolchain "$TC" | grep -qx $T || rustup target add --toolchain "$TC" $T
(cd "$R" && cargo build --release --quiet --bin tinyrust-host)
TINYRUST_HOST=$R/target/release/tinyrust-host
# CANDIDATE: another command that takes tinyrust's arguments (harness/stub/candidate.sh)
[[ -n ${CANDIDATE:-} ]] && TINYRUST_HOST=$(cd "$(dirname "$CANDIDATE")" && pwd)/$(basename "$CANDIDATE")
export TC T TINYRUST_HOST OUT TINYRUST_FLAGS
ORACLE_FLAGS="--edition 2021 --target $T -C overflow-checks=on -C debuginfo=0 -A warnings"
LINK_FLAGS="-C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=yes -C target-feature=+crt-static"
export ORACLE_FLAGS LINK_FLAGS

status=0
if [[ $mode == run-pass || $mode == all ]]; then
	D=$R/tests/run-pass
	# a new directory for each run, OUT/run-ID: Docker Desktop's bind mount
	# can hide from the container a file that the host removed and made
	# again under the same name (every other run)
	rm -rf "$OUT"/run-* "$OUT"/res.* "$OUT/oracle" "$OUT/cand"
	run=run-$(date +%s)-$$
	mkdir -p "$OUT/$run/oracle" "$OUT/$run/cand" "$OUT/$run/in"
	# std as the board has it (docs/m5-rmeta.md): DIR/std.rmeta for
	# the compiles (TINYRUST_LIB), DIR/libstd.a for the links; built with the
	# run's flags, so -Z regalloc=off lowers std's code with v0 too
	mkdir -p "$OUT/$run/std"
	"$TINYRUST_HOST" $TINYRUST_FLAGS -Z build-std -o "$OUT/$run/std" > /dev/null || echo "run.sh: tinyrust-host -Z build-std failed" >&2
	export TINYRUST_LIB=$OUT/$run/std
	selected "$D" | OUT=$OUT/$run D=$D xargs -P "$JOBS" -n 1 bash -c '
		n=$1; src=$D/$n.rs
		ed=$(sed -n "s,^//@ edition: *\([0-9]*\).*,--edition \1,p" "$src")
		of=$ORACLE_FLAGS; [[ -n $ed ]] && of=${of/--edition 2021/$ed}
		# inputs (docs/m6-plan.md 3.5.6): NAME.stdin and "//@ run-args:"
		[[ -f $D/$n.stdin ]] && cp "$D/$n.stdin" "$OUT/in/$n.stdin"
		ra=$(sed -n "s,^//@ run-args: *,,p" "$src")
		[[ -n $ra ]] && printf "%s\n" "$ra" > "$OUT/in/$n.args"
		rustc +$TC $of $LINK_FLAGS -o "$OUT/oracle/$n" "$src" 2> "$OUT/oracle/$n.cerr" || true
		"$TINYRUST_HOST" $TINYRUST_FLAGS $ed --emit=obj -o "$OUT/cand/$n.o" "$src" > /dev/null 2> "$OUT/cand/$n.cerr" || rm -f "$OUT/cand/$n.o"
	' _
	rsrt=
	if [[ $TINYRUST_RUNNER != native ]]; then
		case $RSRT in "$REPO"/*) rsrt=/native/${RSRT#"$REPO"/} ;; *) echo "run.sh: RSRT must be under $REPO" >&2; exit 2 ;; esac
	fi
	if [[ $TINYRUST_RUNNER == native ]]; then
		bash "$H/native.sh" "$OUT/$run" "$RSRT"
	elif [[ -d $REPO/tcc/tinycc ]]; then
		"$REPO/tcc/run-host.sh" bash /native/tinyrust/harness/in-container.sh /native/tinyrust/target/harness/$run "$rsrt"
	else
		docker run --rm -v "$REPO:/native" -v "${WORK_VOLUME:-rp2350-native-work}:/work" rp2350-native-tcc \
			bash /native/tinyrust/harness/in-container.sh /native/tinyrust/target/harness/$run "$rsrt"
	fi
	python3 "$H/compare.py" run-pass "$OUT/$run" "$D" "${args[@]}" || status=1
fi
if [[ $mode == borrowck || $mode == all ]]; then
	D=$R/tests/borrowck
	rm -rf "$OUT/borrowck"
	mkdir -p "$OUT/borrowck"
	# std as the board has it (docs/m5-rmeta.md): DIR/std.rmeta for
	# the compiles (TINYRUST_LIB), DIR/libstd.a for the links; built with the
	# run's flags, so -Z regalloc=off lowers std's code with v0 too
	mkdir -p "$OUT/borrowck/std"
	"$TINYRUST_HOST" $TINYRUST_FLAGS -Z build-std -o "$OUT/borrowck/std" > /dev/null || echo "run.sh: tinyrust-host -Z build-std failed" >&2
	export TINYRUST_LIB=$OUT/borrowck/std
	selected "$D" | D=$D xargs -P "$JOBS" -n 1 bash -c '
		n=$1; src=$D/$n.rs; b=$OUT/borrowck/$n
		rustc +$TC $ORACLE_FLAGS --emit=metadata -o "$b.rmeta" "$src" 2> "$b.oracle.stderr"; echo $? > "$b.oracle.status"
		"$TINYRUST_HOST" --emit=metadata -o "$b.cand.rmeta" "$src" > /dev/null 2> "$b.cand.stderr"; echo $? > "$b.cand.status"
	' _
	python3 "$H/compare.py" borrowck "$OUT" "$D" "${args[@]}" || status=1
fi
exit $status
