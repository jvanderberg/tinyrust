# Performance, Memory & Dependency Cleanup Plan

Generated from a 40-run mixed `codeviz` profile (1× Stage-1 `src/selfhost.rs` + 39 `tests/run-pass/` & `harness/bench/` programs: 2,700 unbiased Mach CPU samples, 658.8 MB / 14.5M+ heap allocations) and the deterministic module/symbol dependency graph.

## Engineering Constraints (from `CONTRIBUTING.md` & `README.md`)

Every change in this plan must respect:
- **`no_std` + `alloc` library, zero external crates:** only `src/main.rs`, `src/selfhost.rs`, and tests may use `std`.
- **Self-hosting subset:** `src/` must keep compiling with `tinyrust` itself (`harness/bootstrap.sh`, `stage1.o == stage2.o` byte-for-byte). Avoid `macro_rules!`, `u128`/`i128` primitives, const-generic structs, `Box<[T]>`, and `Rc<dyn Trait>`.
- **RP2350 `.text` budget:** `./build.sh --rp2350-linux` must stay well under **768 KiB** (currently ~675 KiB). Avoid heavy generic monomorphizations or `core::fmt` bloat.
- **RP2350 small-program peak memory & stack budgets:** `harness/memcheck.sh` enforces **≤ 2,560 KiB** peak (`armrun -atrans8`) on programs ≤ 200 lines and a **64 KiB** fixed stack limit. Retained caches/scratch buffers must cap retained capacity so one large function never pins high water.
- **Zero warnings on `thumbv7m`:** `RUSTFLAGS="-D warnings" cargo build --lib --target thumbv7m-none-eabi --no-default-features --features small,stack-limit`.

---

## Verification Ladder

### L0 — Fast Per-Step Regression Check (~15–30 s, after every step)
1. **Board library zero-warning build:**
   ```sh
   RUSTFLAGS="-D warnings" cargo build --lib --target thumbv7m-none-eabi --no-default-features --features small,stack-limit
   ```
2. **Targeted unit tests:** `cargo test <area>::` (full `cargo test` when touching `ty.rs`, `sema`, or `ir`).
3. **Byte-identical Stage-1 self-host check (~2 s):** Compile `src/selfhost.rs` with `-Z time-passes` and assert `cmp stage1.o baseline_stage1.o` (17,218 functions, 1.47 MB `.text`). None of these changes should alter generated Thumb-2 code or symbol names.
4. **Targeted board peak-RAM spot check** (whenever adding a cache or scratch buffer):
   ```sh
   harness/memcheck.sh --only std_btree std_iter_adapters hello_board
   ```

### L1 — Tier Integration Check (~2–4 min, at the end of each Phase)
1. **Differential & feature tests:**
   ```sh
   cargo test --no-default-features
   harness/gate.sh fast thumb borrowck run-pass
   ```
2. **Board binary build, `.text` budget, ATRANS check & smoke test (emulated under `armrun`):**
   ```sh
   RP2350_LINUX=/Users/joshv/rp2350-native-linux ./build.sh --rp2350-linux
   RP2350_LINUX=/Users/joshv/rp2350-native-linux bash harness/smoke.sh
   ```
3. **Board instruction-count & heap-peak check:**
   ```sh
   RP2350_LINUX=/Users/joshv/rp2350-native-linux bash harness/bench-compile.sh
   ```
4. **Re-profile with `codeviz`:** Re-run the 40-program mixed CPU+memory profile and `codeviz analyze` to confirm the targeted hotspot or dependency edge actually dropped.

### L2 — Comprehensive Pre-Merge Gate (before merging)
1. **Full merge-queue gate** (both feature sets, `thumb`, LIR `run-pass` [652], v0 `run-pass`, `borrowck` [1,495], `std-tests`, `lower-link-test`, `armrun`, `pack` 768 KiB `.text`, full `memcheck` 2,560 KiB small-program gate):
   ```sh
   RP2350_LINUX=/Users/joshv/rp2350-native-linux harness/gate.sh full
   ```
2. **3-stage self-hosting bootstrap (`stage1.o == stage2.o`):**
   ```sh
   bash harness/bootstrap.sh
   ```
3. **Physical RP2350 hardware test (optional final sanity check):** Not required during iteration — `build.sh --rp2350-linux`, `smoke.sh`, `memcheck.sh` (`armrun -atrans8` + 64 KiB stack guard), and `bench-compile.sh` verify the exact board binary, ATRANS contract, `.text` budget, stack depth, and peak memory locally. Run a real-board compile (e.g., `mc-rs`) only at the end if you want real-hardware wall-clock timings.

---

## Phased Implementation Order

### Phase 0 — Baseline & Tooling Prep
- [x] **0.1 Capture baseline numbers:** Record `baseline_stage1.o` SHA-256, host `-Z time-passes`, RP2350 `.text` size (`build.sh --rp2350-linux`), `bench-compile.sh` instructions retired & heap peak, and `memcheck.sh` worst small-program peak.
- [x] **0.2 Bump `codeviz` `memtrace.c` `STACK_TABLE_CAP` (`16384 -> 65536`):** Prevents single huge self-host runs from saturating the allocation stack table so before/after `codeviz` memory comparisons include late-stage codegen stacks.

---

### Phase 1 — Tier 1 CPU & Allocation Hotspots (~25–30% CPU, ~3.5M allocs)
*One isolated commit per step; `stage1.o` must remain byte-identical after each step.*

- [x] **1.1 `Sema::unique_symbol` O(1) suffix tracking** (`src/sema/mod.rs:1469-1483`) — commit `6b3473e5`
  - **Profile:** 67.2 MB / 2.01M allocs (avg 33 B), 4.7% self / 10.9% incl CPU.
  - **Change:** Reuse `syms_used: IdMap` keyed by `base`'s `Sym` to store `next_n >= 2` so repeated collisions resume in O(1) instead of probing `2, 3, ...`.
  - **Verify:** L0 (`cargo test sema::`, 5/5 `.text` byte-identical).

- [x] **1.2 Cache `AdtVariance::compute` once per crate** (`src/borrowck/regions.rs`, `src/borrowck/places.rs`, `src/borrowck/mod.rs`, `src/driver.rs`) — commit `dd12bb53`
  - **Profile:** 8.4% total CPU mixed (`walk` 5.9% + `compute` 2.5%; 6.1% in tests-only) — >50% of borrowck runtime.
  - **Change:** Compute `AdtVariance::compute(tcx)` once per crate via `VarianceCache` in `Front`, pass `Option<&AdtVariance>` into `check_with`, and skip variance in drop-only `elaborate`.
  - **Verify:** L0 (`cargo test borrowck::`, 5/5 `.text` byte-identical).

- [x] **1.3 Eliminate `TyKind::clone()` in `Ck::may_match`, `Tcx::subst`, `Tcx::unsized_tail` + move `is_var` into `src/ty.rs`** (`src/ty.rs`, `src/sema/typeck.rs`, `src/sema/infer.rs`, `src/sema/traits.rs`) — commit `9b01bf61`
  - **Profile:** `<TyKind as Clone>::clone` = 3.7% self CPU mixed / 6.1% tests-only; `Tcx::unsized_tail` = 1.38M 4-byte `xs.clone()` allocs + 2.7% self / 6.7% incl CPU.
  - **Dependency win (Arch #8):** Moving bit-31 `is_var(TyId)` into `src/ty.rs` (re-exported in `sema::infer`) removes the only upward dependency from `ty` into `sema`.
  - **Change:** Borrow `&TyKind` via `Ck::kind_ref` in `may_match`/`may_bind`/`coerce`/`dyn_coerce`/tag checks; fast-path primitive/leaf/empty-arg `TyKind`s in `subst` and `unsized_tail`; guard `derive(Hash)` check in `select_depth` before cloning.
  - **Verify:** L0 (unit tests, 5/5 `.text` byte-identical).

- [x] **1.4 Index trait impls by trait ID + inline `binds` buffer** (`src/sema/mod.rs`, `src/sema/traits.rs`, `src/sema/typeck.rs`, `src/sema/collect.rs`) — commit `50377963`
  - **Profile:** `Sema::select_depth` = 5.9% self CPU + 4.8 MB mem; `Ck::impls_for` + `may_match` = 4.2% self / 8.2% incl CPU.
  - **Change:** Add an intrusive per-trait singly-linked list (`tr_head`/`tr_tail`/`tr_next`, ~7 KiB total) to `Impls`, update all 9 linear scans, use `[Option<TyId>; 8]` stack buffers for small `binds`, and borrow `trait_args` without cloning.
  - **Verify:** L0 + **L1 Phase 1 Integration Check** (`build.sh --rp2350-linux`, `smoke.sh`, `memcheck.sh`, `bench-compile.sh`, `--no-default-features`).

---

### Phase 2 — Tier 2 Memory Churn & Codegen / Host Hot Paths
*Board peak-RAM discipline: cap retained scratch capacities so a single large function cannot hold high water.*

- [x] **2.1 Pre-size & reuse scratch buffers in `isel::select` and `lir::allocate`** (`src/codegen/lower/isel.rs`, `src/codegen/lower/lir.rs`, `src/codegen/lower.rs`) — commit `106d6071`
  - **Profile:** ~30% of heap bytes in the 39 small/medium tests (~100 MB, with `RawVec<Option<Home>>::grow_one` at 12.2 MB); `lir::allocate` + `I::regs` = 9.3% self / 12.6% incl CPU.
  - **Change:** Hoist `let mut ls = Vec::new()` out of the per-local loop in `isel::select`; pre-size `homes`/`words`; reuse `s.reg` and `s.slot_of` in `lir::Scratch` via `allocate_into`; only `shrink_to_fit` `f.code` when excess capacity exceeds 256 instructions.
  - **Verify:** L0 (`cargo test codegen::`, 5/5 `.text` byte-identical).

- [x] **2.2 Reuse a scratch `Body` in `meta::body::decode_body_into`** (`src/meta/body.rs`, `src/meta/mod.rs`, `src/driver.rs`) — commit `d28aca89`
  - **Profile:** #1 allocator overall in mixed batch (13.3% / 87.5 MB across 201k allocs; 15.0% in tests-only).
  - **Change:** Add `decode_body_into(blob, remap, &mut Body)` reusing cleared `locals`/`blocks`/per-block `stmts`/`box_frees` across streamed codegen chunks in `driver.rs`, capping retained capacities (`locals <= 256`, `blocks <= 128`, `stmts <= 64`, `box_frees <= 32`).
  - **Verify:** L0 (`cargo test driver::`, 5/5 `.text` byte-identical).

- [x] **2.3 In-memory `std.rmeta` backing in host `HostFile`** (`src/main.rs`) — commit `419cf5b7`
  - **Profile:** `HostFile::read_at` = 3.6% CPU mixed / 6.6% CPU in small tests-only from unbuffered `pread` syscalls.
  - **Change:** Back `HostFile` with `Vec<u8>` via `std::fs::read` (host binary only; board port keeps lazy `FileAt` untouched — zero board RAM or `.text` impact).
  - **Verify:** L0 + **L1 Phase 2 Integration Check** (`build.sh --rp2350-linux`, `smoke.sh`, `memcheck.sh` back at exact 2,408 KiB baseline).

---

### Phase 3 — Tier 3 Dependency Graph Cleanups
*Pure structural refactors; `stage1.o` remains byte-identical and `codeviz` verifies edge removal.*

- [x] **3.1 Decouple `syntax::item` → `target`** (`src/syntax/item.rs`, `src/syntax/parse.rs`, `src/syntax/mod.rs`, `src/sema/{mod,consts,typeck}.rs`) — commit `34203427`
  - Pass `CfgEval { word, value }` into `parse_items_cfg`/`parse_body_cfg` so `src/syntax/` has zero code dependencies on `crate::target`.
  - **Verify:** L0 (`cargo test syntax::`, 5/5 `.text` byte-identical).

- [x] **3.2 Make `borrowck::regions` → `borrowck::loans` strictly one-way** (`src/borrowck/{mod,regions,loans,moves,tests}.rs`) — commit `64018aa9`
  - Move two-phase `activations` into `borrowck::regions` and test timing helpers (`lap`, `PHASE_US`, `PHASE_ALLOCS`) into `borrowck/mod.rs` so neither `regions` nor `moves` depends on `loans`.
  - **Verify:** L0 (`cargo test borrowck::`, 5/5 `.text` byte-identical).

- [x] **3.3 Remove `sema::typeck` → `ir::{build, print, validate}` back-edges** (`src/sema/mod.rs`, `src/sema/typeck.rs`) — commit `dc721a59`
  - Move `Sema::check_fn`, `Sema::check_fn_in`, `Sema::push_body`, and `str_builtin_fn` into `src/sema/mod.rs` so `sema::typeck` has zero direct dependencies on `crate::ir::*`. (Kept `sema::rt`/`sema::fmt` in `sema` to avoid `.text` bloat on RP2350.)
  - **Verify:** L0 + **L2 Comprehensive Final Integration Gate** (`harness/gate.sh full` + `bash harness/bootstrap.sh` + final `codeviz` mixed-batch profile & graph diff).

---

## Verified Results (Before → Wave 1 → Wave 2+3 → Wave 4)

| Metric | Original Baseline | After Wave 1 | After Wave 2+3 | After Wave 4 | Total Delta |
|---|---:|---:|---:|---:|---:|
| Host `-Oz` LTO self-host (`src/selfhost.rs`) total | 2,911 ms | 1,839 ms | 1,540 ms | **1,461 ms** | **-49.8% (1.99×)** |
| — `analysis` | 1,722 ms | 902 ms | 651 ms | **651 ms** | **-62.2% (2.65×)** |
| — `borrowck` | 424 ms | 193 ms | 189 ms | **190 ms** | **-55.2% (2.23×)** |
| — `codegen` | 765 ms | 744 ms | 700 ms | **620 ms** | **-19.0% (1.23×)** |
| 40-run mixed `codeviz` CPU samples (1 kHz Mach) | 2,700 | 1,660 | 1,333 | **1,264** | **-53.2% (2.14×)** |
| 40-run mixed `codeviz` heap allocations | 12,781,958 | 7,718,285 | 4,130,395 | **3,868,895** | **-69.7% (-8.91M)** |
| 40-run mixed `codeviz` heap bytes | 658.8 MB | 591.4 MB | 484.8 MB | **458.5 MB** | **-30.4% (-200.3 MB)** |
| RP2350 `bench-compile.sh` (`std_iter_closures.rs`) | — | 163.22M insns | 135.47M insns | **127.28M insns** | **-22.0% (-35.94M vs W1)** |
| RP2350 `.text` (`build.sh --rp2350-linux`, budget 768 KiB) | 691,992 B (675 KiB) | 692,188 B (675 KiB) | 697,916 B (681 KiB) | **700,932 B (684 KiB)** | +8.9 KiB (84 KiB headroom) |
| RP2350 `memcheck` (`std_btree`, budget 2,560 KiB) | 2,408 KiB | 2,408 KiB | 2,436 KiB | **2,360 KiB** | **-48 KiB (200 KiB headroom)** |
| `harness/gate.sh full` (all 12 suites) | — | 12/12 PASS (733 s) | 12/12 PASS (623 s) | **12/12 PASS (612 s)** | **-121 s (-16.5% vs W1)** |
| `harness/bootstrap.sh` (3-stage self-hosting) | — | `stage1.o == stage2.o` | `stage1.o == stage2.o` | **`stage1.o == stage2.o`** | byte-for-byte identical |

### Wave 2 & Wave 3 Follow-Up Optimizations (Commits `a59b8a57`..`2e25fce1`)
- [x] **W2.1 `sized_self` short-circuit + zero-alloc `unsized_tail` + `subst` fast paths** (`a59b8a57`): eliminated `Sema::sized_self` (11.6% CPU) and ~4.5M `TyId::to_vec`/`subst_all` allocs.
- [x] **W2.2 `Paged64<T>` bitshift indexing for `TyStore`** (`81e67b0e`): replaced runtime integer division in `Tcx::kind` with `i >> 6` / `i & 63`, cutting `Paged::index` ARM instructions on `std_iter_closures.rs` by 43.9% (`6.59M → 3.69M`).
- [x] **W2.3 Stack-buffer `lir::I::regs_buf`** (`97e5cfc9`): removed `dyn FnMut` indirect dispatch across LIR `operands`/`dce`/`reg_counts` (`67 → 23` incl CPU samples).
- [x] **W2.4 Hash-indexed `Sema::instances` (`InstanceMap`)** (`6304cdb1`): eliminated O(N²) `Vec::insert` shifts during monomorphization and `import_std_from`.
- [x] **W2.5 Reusable `lir::Func` + zero-alloc `regalloc::for_each_succ`/`has_succ`** (`bdaaf9c7`): eliminated 126k `successors` `Vec<Bb>` allocs and ~26.7 MB of `Vec<lir::I>` `grow_one` churn.
- [x] **W3.1 Pooled `BodyScratch` + `Rmeta::body_blob_into` + `BodySink::body_ref`** (`2e25fce1`): recycled `Body`, `Vec<Stmt>`, and raw blob buffers across generic instantiations and streamed codegen, cutting another `-65.4 MB` from the 40-run mixed batch.

### Wave 4 Follow-Up Optimizations (Commits `fbdae7ff`..`048018ba`)
- [x] **W4.1 Shared LIR `reg_counts` + direct `I::remap`** (`fbdae7ff`): computed `reg_counts` once before `dce`, updated counts in place across reverse fixpoint `dce` and `fuse_index`, reused directly in `coalesce`, added `I::remap` eliminating `dyn FnMut` in `coalesce`, skipped alias/remap when only `GONE` copies exist, and kept reused `Func::code` capacity up to 512 instructions.
- [x] **W4.2 `meta::leb` 1-byte varint fast paths + buffer reuse** (`53b573fe`): added `< 0x80` direct 1-byte fast paths in `Rd::u`, `Win::u32`, and `Win::u`, switched `Fill` to `fill_into` reusing `Win::buf`, added `Rmeta::read_in_into`, and reused a capped scratch buffer in `StdLines`.
- [x] **W4.3 `isel::Scratch` reuse + fused `Facts::build_with_counts` + drop redundant `konst`** (`e8d65e0c`): deleted redundant `konst: Vec<Option<Const>>`, replaced `fdest: Vec<Option<Place>>` with `Vec<u32>` block indices (zero `Place` clones), fused `use_counts`/`preds`/`Facts` into one IR pass, and reused all 23 `isel` scratch vectors via a 24 KiB-capped `isel::Scratch` (cutting `std_btree` peak RAM by `-76 KiB` and `-Oz` self-host `codegen` by `-80 ms`).
- [x] **W4.4 `borrowck` per-body CSR/call/`BitSet` clone elimination** (`048018ba`): lazily reused a scratch `BitSet` in `moves::Checker::operands_in_order`, switched `Cfg::new`, `Graph::new`, and `loans::check` to in-place CSR construction, eliminated `fd.params.clone()` and `dest.clone()` in `regions::call` via `subst_sig`, and shared liveness scratch buffers across both loops in `regions::solve`.

### Remaining Top Hotspots (Potential Wave 5 Candidates)
- `<TyId as [_]::to_vec>::to_vec`: **1.14M allocs** (`5.84 MB`, `2.0%` self CPU) — cloning `&[TyId]` slices in sema/ty.
- `ir::build::B::{finish, seal, new_block}`: **85.3 MB** (`139k` allocs) — pooling `ir::build::B` scratch buffers across bodies.
- `Rmeta::read_in_into`: **17.45 MB** (`78.7k` allocs) — remaining callers passing fresh `Vec::new()`.
- `lir::allocate_into`: **13.0% self / 22.1% incl CPU** (8.47M insns on `std_iter_closures.rs`).

### Per-Hotspot & Dependency Edge Verification (`codeviz`)
- `Sema::unique_symbol`: CPU incl `295 → 11` (-96.3%), self mem `67.2 MB (2.01M allocs) → 0.0 MB (0 allocs)`
- `AdtVariance`: CPU `226 → 0` (-100%), allocs `5,287 → 41` (-99.2%)
- `<TyKind as Clone>::clone`: CPU self `92 → 3` (-96.7%); `Tcx::unsized_tail` self mem `8.4 MB (1.88M allocs) → 0`
- `Sema::select_depth`: CPU self `149 → 13` (-91.3%); `Ck::impls_for` self `77 → 4` (-94.8%); `Ck::may_match` self `36 → 3` (-91.7%), mem `6.1 MB (1.19M allocs) → 0`
- `lir::allocate`: self mem `11.0 MB (19k allocs) → 0`; `isel::select` CPU incl `265 → 205` (-22.6%)
- `meta::body::decode_body_into`: self mem `87.5 MB → 76.8 MB` (even with 4× more unique stacks captured)
- `HostFile::read_at`: CPU incl `98 → 0` (-100%)
- Dependency edges removed (`before → after`): `ty → sema::infer` (`3 → 0`), `syntax::item → target` (`12 → 0`), `borrowck::regions → borrowck::loans` (`21 → 0`), `borrowck::moves → borrowck::loans` (`6 → 0`), `sema::typeck → ir::{build, print, validate}` (`9 → 0`).
