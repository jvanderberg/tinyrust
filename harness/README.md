# Differential test harness

The harness compares `tinyrust` against the pinned `rustc` toolchain (`rust-toolchain.toml`).

- **`run-pass`**: compiles each test with `rustc` (`armv7-unknown-linux-musleabi`, static musl) and with `tinyrust`, links the `tinyrust` object, runs both 32-bit Arm binaries under `armrun` or `qemu-arm`, and compares outcomes.
- **`borrowck`**: runs `rustc --emit=metadata` and `tinyrust --emit=metadata` on the host and compares accept/reject decisions and error codes.
- **`bootstrap.sh`**: runs the 3-stage self-hosting bootstrap (`stage1.o == stage2.o`).

See [tests/README.md](../tests/README.md) for the test corpus layout.

## Common commands

```sh
bash harness/run.sh                                # run-pass and borrowck
bash harness/run.sh run-pass --milestone M1        # filter by milestone tag
bash harness/run.sh run-pass --only hello fizzbuzz # run specific tests
bash harness/run.sh run-pass --regalloc=off        # test v0 fallback lowering
bash harness/run.sh run-pass --bless               # regenerate *.stdout and *.outcome from rustc
bash harness/run.sh borrowck                       # borrow-checker corpus only
bash harness/bootstrap.sh                          # 3-stage self-hosting bootstrap
bash harness/gate.sh fast run-pass borrowck        # timed gate runner
```

## Runners and linking

Three execution setups are supported:

### 1. Native host runner (`armrun` + `armv7m-tcc`, macOS and Linux)

```sh
brew install unicorn arm-none-eabi-gcc   # Debian/Ubuntu: libunicorn-dev gcc-arm-none-eabi
bash harness/native-setup.sh             # builds armv7m-tcc and armrun into ~/.cache/rp2350-native-work
```

`native-setup.sh` uses `RP2350_LINUX` (default `../`) for TinyCC patches and the `rp2350-native-linux` musl sysroot (`out/atrans-sysroot.tar.gz`). Once built, `runner.sh` selects `TINYRUST_RUNNER=native` automatically.

[`armrun`](armrun/armrun.c) runs static 32-bit Arm Linux musl binaries on Unicorn (without Docker or `qemu-arm`), implementing the ELF loader, Linux syscalls, green threads (`clone(CLONE_THREAD)` + futexes), signals, and instruction histograms (`-hist` / `-trace`) for benchmarks.

### 2. Standalone Linux / CI runner (`qemu-arm` + `rust-lld`)

Without `rp2350-native-linux` or TinyCC (as in [.github/workflows/ci.yml](../.github/workflows/ci.yml)), install `gcc-arm-none-eabi`, `qemu-user`, musl ARM headers (`SYSROOT`), and `rustup target add armv7-unknown-linux-musleabi`, then run:

```sh
TINYRUST_RUNNER=native \
TINYRUST_EXEC=qemu-arm \
TINYRUST_LINK_CMD="$PWD/harness/lld-link.sh" \
SYSROOT=/path/to/musl-arm-sysroot \
bash harness/run.sh run-pass
```

`harness/lld-link.sh` links Thumb-2 objects using `rust-lld`, `rustc`'s bundled `armv7-unknown-linux-musleabi` `crt*.o`/`libc.a`, and `arm-none-eabi-gcc`'s soft-float `libgcc.a`. `harness/bootstrap.sh` falls back to `lld-link.sh` and `qemu-arm` automatically when `armv7m-tcc` or Unicorn are absent.

### 3. Container runner (`TINYRUST_RUNNER=docker`)

Uses the `rp2350-native-tcc` Docker image and `rp2350-native-work` volume (`harness/in-container.sh` with `qemu-arm`), assuming `tinyrust/` is checked out as a submodule of `rp2350-native-linux`.

## How `run-pass` compares results (`compare.py`)

- **stdout**: line by line. Text and integers must match exactly; floating-point numbers (`.`, exponent, `inf`, `NaN`) are compared numerically as `f64` or after rounding both to `f32`.
- **Exit class**: `0`, `101` (panic), or `other` (non-zero exit, signal, or timeout `124`).
- **Panic location**: `LINE:COL` parsed from `panicked at FILE:LINE:COL:` on stderr (file path and message wording are not compared).

Expected outputs (`NAME.stdout`, `NAME.outcome`) are committed next to each test. Every run also checks that `rustc` still agrees with the committed expectations.

## How `borrowck` compares results

Each test in `tests/borrowck/` carries `//@ expect: accept`, `//@ expect: reject`, or a comma-separated list of `rustc` error codes. The harness verifies the oracle matches `//@ expect:` and compares `tinyrust` against it. False rejects fail the run; missed errors are counted as `MISS`. Entries marked `//@ known: OWNER: REASON` (tracked in [tests/borrowck/KNOWN.md](../tests/borrowck/KNOWN.md)) do not fail while broken and fail with `FIXED` once they start passing so the annotation gets cleaned up.

## Other scripts

- `harness/bootstrap.sh`: builds Stage 0, compiles `src/selfhost.rs` to `stage1`, runs smoke tests (`--version`, `-Z spawn`, `hello.rs`), compiles `src/selfhost.rs` again with `stage1`, and checks `cmp stage1.o stage2.o`.
- `harness/memcheck.sh`: measures `rp2350-native-linux` compiler peak memory under `armrun -atrans8` across `tests/run-pass/` (gating programs of 200 lines or fewer at 2,560 KiB).
- `harness/board-port.sh` / `harness/smoke.sh`: builds and smoke-tests the `rp2350-native-linux` port against this tree.
- `harness/fetch-rustc-tests.sh`: fetches upstream `rustc` borrowck/NLL UI tests at the pinned toolchain commit into `~/.cache/rsc-infra/rustc-tests/`.
- `harness/fuzz.sh`: runs the differential fuzzer (see [fuzz/README.md](fuzz/README.md)).
