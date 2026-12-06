# Test suites

This directory contains Cargo integration tests and the differential corpora driven by [harness/run.sh](../harness/README.md).

- `tests/selfhost.rs`: Cargo integration tests (`cargo test`) covering `U128`/`I128`, `Paged`, `alloc` imports/macros, glob shadowing, `--cfg`/`#[cfg]`, tuple destructuring assignment, generic inherent associated consts, `Hash::hash_slice`, and newer `std-lite` APIs.
- `tests/run-pass/`: 652 executable Rust programs compared against `rustc`.
- `tests/borrowck/`: 1,495 accept/reject borrow-checker and NLL tests.
- `tests/coverage/`: targeted feature coverage probes (see [coverage/README.md](coverage/README.md)).
- `tests/ports/`: real-world crate porting status notes ([ports/STATUS.md](ports/STATUS.md)).

> Note: Cargo automatically compiles `tests/*.rs` and `tests/*/main.rs`, so do not name any corpus file `main.rs`.

## `run-pass/`

Each test is a standalone Rust program tagged with a milestone comment (`//@ milestone: M1` through `M6`) and optional directives:

- `//@ edition: 2024`: compile with edition 2024.
- `//@ run-args: ARG1 ARG2`: pass command-line arguments.
- `NAME.stdin`: file fed to stdin when present.
- `//@ max-text: BYTES` / `//@ max-text-v0: BYTES`: upper bound on emitted code size to catch lowering regressions.

Beside each `NAME.rs` are the committed `rustc` expectations: `NAME.stdout` and `NAME.outcome` (`class=0`, `class=101 panic=LINE:COL`, or `class=other status=N`). After modifying or adding a test, regenerate its expectations with:

```sh
bash harness/run.sh run-pass --bless --only NAME
```

Tests named `std_*.rs` also run through `bash std-tests/run.sh` to validate `std-lite` directly under host `rustc`.

Values that `rustc` would reject at compile time (such as constant arithmetic overflow or out-of-bounds constant indices) should be passed through function parameters so the check runs at runtime.

## `borrowck/`

Accept/reject tests checked via `rustc --emit=metadata` and `tinyrust --emit=metadata`, each annotated with:

```rust
//@ milestone: M3
//@ expect: E0502   // or `accept`, `reject`, or comma-separated codes
```

The directory includes handwritten accepted cases (`ok_*`), error cases (`err_*`), lifetime-parameterized ADTs (`*_lt_*`), generic move/copy checks, a 1,000-line stress test (`stress_1k.rs`), and `rustc_*` UI tests imported from upstream `rust-lang/rust` at the pinned toolchain commit via `harness/fetch-rustc-tests.sh` and `harness/import-rustc-tests.py`. Known divergences are tracked in [borrowck/KNOWN.md](borrowck/KNOWN.md).
