# Differential fuzzer (`harness/fuzz`)

Generates random, valid, deterministic Rust programs in `tinyrust`'s subset, compiles them with both `rustc` and `tinyrust`, executes both 32-bit Arm binaries, and automatically reduces any divergence into `harness/fuzz/found/`.

## Usage

```sh
bash harness/fuzz.sh --minutes 30              # fuzz for 30 minutes, reducing findings
bash harness/fuzz.sh --n 480 --seed 1000       # run 480 seeds starting at 1000
bash harness/fuzz.sh --n 96 --no-reduce        # classify only, skip reduction
bash harness/fuzz.sh --reduce found/X/orig.rs  # re-reduce a saved case
bash harness/fuzz.sh --check a.rs b.rs         # classify specific files
python3 harness/fuzz/gen.py 1234               # print one generated program
```

### Generator and runner flags

- Batching & sizing: `--batch B` (default 48), `--jobs J`, `--size X`, `--hazard P` (rate of runtime-panicking ops, default 0–0.08 per seed), `--max-reduce N`, `--node-max N`.
- Feature groups: `--drop 0|1` (non-`Copy` types and `Drop`), `--clone`, `--heap` (`Vec`, `String`, `Box`), `--conv` (`Default`, `From`/`Into`, `?`), `--eq`, `--ord`, `--enums` (enums & niche layouts), `--m5` (generics & traits), `--m6` (closures), `--m7` (iterators, `VecDeque`, `HashMap`, sorting, `Display`/`Debug`, const-generic fns/impls, threads, `Path`, `#[repr(C)]`/unions), `--dyn` (trait objects, implies `--m7`), `--num` (primitive methods), `--io` (`env::args`, stdin, `std::fs`, `process::exit`).
- Compiler & filtering: `--tinyrust-flags "-Z regalloc=off"` (or `TINYRUST_FLAGS`), `TINYRUST_HOST=/path/to/tinyrust`, `FUZZ_TIMEOUT=10`, `--no-known`, `--known-triggers`.

## How a batch runs

1. `gen.py` generates a batch of valid programs from consecutive seeds (loops are bounded, locals/borrows satisfy borrowck by construction, and arithmetic is masked outside intentional hazard sites).
2. Host `rustc` (`armv7-unknown-linux-musleabi`, `-C panic=abort`, `-C overflow-checks=on`) and `tinyrust --emit=obj` compile the batch in parallel. `-C panic=abort` is used for the oracle so unwinding destructors don't differ from `tinyrust`'s aborting panics (SIGABRT after a panic message maps to status class 101).
3. Either `harness/native.sh` (`armrun` on host, the default) or `harness/in-container.sh` (`qemu-arm` in Docker) links and executes both binaries.
4. `compare.py` compares stdout, exit class, and panic `LINE:COL`. `tinyrust-bloat` (oversized functions) and `tinyrust-slow` (>5 s compile) are also flagged even when outcomes match.

## Finding classes

| Class | Meaning |
| --- | --- |
| `tinyrust-reject` | `tinyrust` rejected a program that `rustc` accepted |
| `tinyrust-unsupported` | `tinyrust` reported "not supported" / "not implemented" |
| `tinyrust-crash` | `tinyrust` panicked or exited abnormally |
| `tinyrust-bloat` | Single function exceeded size/expansion thresholds (`FN_MAX` / `FN_RATIO`) |
| `tinyrust-slow` | Compile took over 5 s or hit the 60 s timeout |
| `link-fail` | `tinyrust` object failed to link |
| `cand-crash` | `tinyrust` binary crashed or timed out when the oracle succeeded |
| `wrong-outcome` | Exit class or panic `LINE:COL` differed |
| `wrong-output` | Stdout differed |
| `gen-invalid` | `rustc` rejected the generated program (generator bug, saved unreduced) |
| `known` / `limit` | Matched an entry in `KNOWN` or documented limits (e.g. 256-level nesting); counted only |

## Reduction and `found/`

`reduce.py` delta-debugs failing programs (dropping whole blocks, unwrapping control flow, ddmin over lines, simplifying binary expressions) while keeping `rustc` acceptance and the original failure class/signature.

Each unique signature is saved in `harness/fuzz/found/<name>/`:

- `min.rs` (or `orig.rs` if unreduced): minimized reproducer.
- `info.txt`: failure class, signature, seed/flags, diff, and pass timings.
- `seeds.txt`: up to 20 seeds reproducing the same signature (with the `gen.py` commit hash).
- `sigs.txt`: normalized signatures deduplicated into this directory.

Once a bug is fixed and `fuzz.sh --no-known --check` passes on its reproducer, remove its directory from `found/`.
