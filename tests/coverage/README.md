# tests/coverage: the coverage audit

Probes of common Rust, one per checklist item in
[docs/coverage.md](../../docs/coverage.md), which also holds the
matrix and the ranked gap list. Owner: worker A (M6), branch `rsc6/coverage`.

```sh
tests/coverage/run.sh                      # every probe; writes results.tsv and results.md
tests/coverage/run.sh --only str iter/zip  # an area or single probes (results not saved)
python3 tests/coverage/counts.py docs/coverage.md   # the checklist's counts table
```

- `AREA/NAME.rs` is a probe when it has a `//@ rank: N` line; other `.rs`
  files are helpers (a `mod foo;` file). `//@ item:` and `//@ src:` say
  what it covers, `//@ by-design: WHY` marks what tinyrust leaves out on purpose,
  and `//@ run-args:` and `NAME.stdin` are its inputs, as in run-pass.
- A probe is valid under rustc 2021 and prints something deterministic. It
  doesn't print HashMap order or addresses.
- `run.sh` builds each probe with the harness's oracle
  (rustc, armv7-unknown-linux-musleabi) and with tinyrust-host (the M6 std via
  `-Z build-std`), runs both through the harness's runner (`runner.sh`:
  `native.sh` and armrun by default, `TINYRUST_RUNNER=docker` for
  `in-container.sh` and qemu-arm), and `classify.py` sorts them into
  `works`, `wrong`, `reject-c`, `reject-l`, `design`, `crash`, plus
  `probe-error` (fix the probe) and `not-run`.
- `results.tsv` has one line per probe: probe, rank, class, and the first
  error or difference.
- The runtime is runner.sh's `tinyrust_rsrt`: `runtime/librsrt.a`, or
  `runtime/build-native/librsrt.a` (built when stale) with the native
  runner. Native needs `harness/native-setup.sh` run once.
- `TINYRUST_TREE=DIR/tinyrust RESULTS=results-preview run.sh` runs another tree's
  tinyrust-host, std and runtime (a preview merge) against the same probes.
- `gaps.py` groups every error in `results.tsv` into gap keys (a missing
  `T::method`, a std path, or the message) and weights each one by the
  probes it blocks (8 / 4 / 2 / 1 for ranks 1–4). docs/coverage.md's
  top-30 list is made from it by hand.
- On the shared Mac, wrap each heavy step in `~/.cache/rsc-heavy/heavy.sh`
  (at most two heavy jobs at a time): first the tinyrust-host build, then the
  run (see run.sh's header). run.sh keeps `JOBS` and `CARGO_BUILD_JOBS` at
  3.
