# Feature coverage probes (`tests/coverage`)

Small, self-contained Rust programs probing individual language features and `std` methods, paired with the checklist and gap matrix in [docs/coverage.md](../../docs/coverage.md).

## Usage

```sh
bash tests/coverage/run.sh                      # run all probes; updates results.tsv and results.md
bash tests/coverage/run.sh --only str iter/zip  # run one area or specific probes (does not overwrite results)
python3 tests/coverage/counts.py docs/coverage.md
```

## Probe format

A file `AREA/NAME.rs` is treated as a probe when it contains `//@ rank: N` (1 = most common, 4 = rare); other `.rs` files in the directory are module helpers. Optional directives:

- `//@ item:` / `//@ src:`: checklist entry and reference source.
- `//@ by-design: WHY`: feature intentionally outside `tinyrust`'s subset.
- `//@ run-args:` and `NAME.stdin`: runtime inputs (same format as `tests/run-pass/`).

Probes must compile under `rustc` edition 2021 and produce deterministic output (no `HashMap` iteration order or pointer addresses).

## How it runs

`run.sh` builds each probe with `rustc` (`armv7-unknown-linux-musleabi`) and with `tinyrust`, runs both through `harness/runner.sh` (`native.sh` + `armrun` by default, or `TINYRUST_RUNNER=docker`), and classifies each result via `classify.py` into `works`, `wrong`, `reject-c` (compile error), `reject-l` (link error), `design`, `crash`, `probe-error`, or `not-run`.

- `results.tsv` records one row per probe (`probe`, `rank`, `class`, and first error/diff).
- `gaps.py` groups failures into gap keys weighted by rank (8 / 4 / 2 / 1 for ranks 1–4).
- Set `TINYRUST_TREE=DIR/tinyrust RESULTS=results-alt` to run the probes against another checkout without overwriting `results.tsv`/`results.md`.
