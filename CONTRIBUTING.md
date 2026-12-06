# Contributing to tinyrust

This guide covers the repository layout, internal pass interfaces, runtime install layout, coding conventions, and intentional differences from `rustc`. For a high-level overview, see [README.md](README.md).

```sh
cargo test                                                                          # unit & integration tests
cargo build --lib --target thumbv7m-none-eabi --no-default-features --features small,stack-limit
bash std-tests/run.sh                                                               # std-lite vs rustc std
bash harness/run.sh                                                                 # run-pass & borrowck suites
```

See [harness/README.md](harness/README.md) for running the differential suites, fuzzer, memory checks, and self-hosting bootstrap.

## Repository layout

| Path | Contents |
| --- | --- |
| `src/syntax/` | Lexer, parser, arena AST, and interner |
| `src/sema/` | Module loading, name resolution, type checking, trait solving, const eval, and monomorphization |
| `src/ty.rs` | Interned types and crate tables (`Tcx`) shared across passes |
| `src/ir/` | CFG IR definitions (`mod.rs`), builder, printer, and validator |
| `src/borrowck/` | Initialization, moves, NLL loan checking, and drop elaboration |
| `src/codegen/` | Type layout, Thumb-2 lowering (LIR + v0 fallback), register allocation, and ELF writer |
| `src/meta/` | `.rmeta` serialization/deserialization for `std-lite` and build ID tracking |
| `src/driver.rs` | CLI parsing, pass orchestration, and linker invocation |
| `src/target.rs` | Built-in target, `rustc` target-spec JSON parser, and `cfg` evaluation |
| `src/sys.rs`, `src/main.rs` | `Sys` trait and host CLI entry point |
| `src/selfhost.rs` | Single-crate Linux entry point used to self-host `tinyrust` |
| `std/`, `std-tests/` | `std-lite` (subset Rust source) and its host comparison tests |
| `runtime/` | `librsrt.a` C runtime and its ABI header (`runtime/rsrt.h`) |
| `tests/`, `harness/` | Integration tests (`tests/selfhost.rs`), differential corpora, harness scripts, and fuzzer |
| `.github/workflows/ci.yml` | GitHub Actions workflow covering tests, `run-pass`, and 3-stage self-hosting |

## Install and lookup layout

`src/driver.rs` locates libraries, linker, and scratch directories as follows (`TARGET` is the target name, e.g. `thumbv7em-unknown-linux-musleabi`):

| Resource | Lookup order |
| --- | --- |
| `std.rmeta`, `libstd.a`, `librsrt.a` | `TINYRUST_LIB/` if set; otherwise `PREFIX/lib/tinyrust/TARGET/` when invoked from `PREFIX/bin/tinyrust`, or `lib/TARGET/` beside the binary elsewhere; falling back to `Sys::default_lib_dir` or `/usr/lib/tinyrust`, plus `/TARGET/`. |
| Standard library metadata | Loaded from `LIB/std.rmeta` on every compile (missing or mismatched build ID is an error). `tinyrust -Z build-std -o LIB` generates `std.rmeta` and `libstd.a`; `-Z std=source` compiles from the embedded `std/` source instead. |
| Linker | Target spec's linker, overridden by `-C linker=PROG` (or `TINYRUST_CC` for `cc`-flavor linkers). `cc` flavor runs `cc PRE.. -o OUT OBJ LIB/libstd.a LIB/librsrt.a POST.. [-g]`. `lld` flavor runs `ld.lld PRE.. -static -o OUT OBJ LIB/libstd.a LIB/librsrt.a -lc POST..`. Bare `*.o` files in `PRE`/`POST` are searched in `-L` paths and then `LIB`. `-C link-arg=ARG` appends after `OBJ`. |
| Scratch directory | `TINYRUST_TMP`, then `Sys::default_scratch_dir`, then the output file's directory. For objects larger than 256 KiB, `TCC_LINK_SCRATCH` is set to the scratch directory. |

On `rp2350-native-linux`, libraries live in `/mnt/sd/extras/tinyrust/lib/thumbv7em-atrans-linux-musleabi/`, TinyCC is at `/usr/bin/cc`, and scratch defaults to `/mnt/sd/.tinyrust-tmp`.

## Internal interfaces

- **Streaming bodies:** Semantic analysis passes each finished `Body` to a `BodySink`. The driver prints it (`--emit=ir`), runs borrow checking and drop elaboration, hands it to `codegen::lower::Session::add_body` (or spills it on `small` builds), and drops it immediately so the whole program's IR is never resident at once. Codegen incrementally declares any new functions and statics added to `Tcx` since the previous body.
- **Generics:** Each generic function is type-checked, built, and borrow-checked once using opaque `Param` types (with `FnDef.copy_params` recording `Copy` parameters). Monomorphization produces concrete `FnDef` instances (`instance_of`) by substituting the generic body; concrete instances skip borrow checking.
- **Drop elaboration:** `borrowck::elaborate` rewrites `Drop` statements after `check_body` and before lowering. Drop glue is synthesized as normal IR by `sema`, and codegen emits a call to the type's glue function.
- **Runtime ABI:** Defined in `runtime/rsrt.h`. The user entry symbol is `int rs_user_main(void)`; the runtime supplies `main`.
- **`FnKind`:** `Foreign` denotes a Rust-ABI function defined in another object (non-generic `libstd.a` functions): it uses the Rust ABI (8-byte returns in `r0`/`r1`) and is emitted as an undefined global. `Extern` is reserved for C and runtime functions (AAPCS, with 8-byte struct returns passed via hidden `r0` pointer). Generic library functions remain `Local` (`generics > 0`) with their serialized IR blob in `std.rmeta` and are instantiated in the user crate.
- **Layout invariants:** `String` and `Vec<u8>` must keep the `{ptr, cap, len}` field layout because `rs_string_sink` in `runtime/io.c` writes directly into it.
- **Relocations and constants:** String literals, panic location records, and vtables each get a local symbol (`Asm::mov_addr` addends are limited to `i16`). Forward calls within the same object remain relocations.
- **Arguments and panics:** `rs_arg` returns raw bytes; `std::env::args()` validates UTF-8 and panics on invalid input. Panic output uses `rustc`'s `thread 'main' (TID) panicked at FILE:LINE:COL:` format.
- **Local items in bodies:** Items declared inside function bodies (`fn`, `struct`, `enum`, `const`, `impl`) are collected when type checking enters their block rather than during top-level collection. An `impl` inside a body is visible only from that block onward, so an impl in a body for an outer type will not be seen by earlier functions (unlike `rustc`, where impls are crate-global).
- **Slice patterns:** Lowered using `Proj::ConstIndex` and `Proj::Subslice`.
- **Not implemented:** Ryu float formatting (uses `runtime/fmt_float.c`), `{:p}` pointer formatting, and `RUST_BACKTRACE`.

## Conventions

- **No external crates, `no_std` + `alloc` library:** Only `src/main.rs`, `src/selfhost.rs`, and tests may use `std`. Keep zero `crates.io` dependencies.
- **Stay within the self-hosting subset:** `src/` must continue to compile with `tinyrust` itself (`harness/bootstrap.sh`, enforced in CI). Avoid `macro_rules!`, `u128`/`i128` primitives (use `util::U128`/`I128`), const-generic structs, `Box<[T]>`, and `Rc<dyn Trait>` (use `Rc<Box<dyn Trait>>`).
- **Watch RP2350 Linux `.text` size:** Keep `./build.sh --rp2350-linux` well under the 768 KiB `.text` budget (avoid unnecessary `core::fmt` machinery and heavy generic instantiations on hot paths).
- **Zero warnings on `thumbv7m`:** CI builds the `thumbv7m-none-eabi` `small,stack-limit` library with `RUSTFLAGS="-D warnings"`.

## Known differences from rustc

These differences are intentional where matching `rustc` would add disproportionate code size or complexity:

- **Wide characters in panic columns:** `tinyrust` counts columns in Unicode scalar values (`char`), while `rustc` counts display width, so East Asian Wide characters earlier on a line shift column numbers by 1 vs 2.
- **`Range<u64>` / `Range<i64>` `.len()`:** Accepted by `std-lite` on 32-bit targets (where `rustc` rejects it because `usize` is 32 bits).
- **By-value array iteration:** `array.into_iter()` and `for x in array` allocate a `Vec` and use `vec::IntoIter`. Output and drop order match `rustc`, though the iterator type and heap allocation differ.
- **Hash iteration order:** `HashMap` and `HashSet` use FNV-1a and open addressing rather than SipHash, so iteration order differs from `rustc` (which randomizes order anyway).
- **Return-position `impl Trait`:** `tinyrust` checks the trait bound on the hidden type, then exposes the concrete type to callers (allowing inherent methods, concrete assignment, and unification across functions that `rustc` rejects). `-> impl Copy` bounds are not enforced. Lifetime capture follows edition rules (all input lifetimes in 2024; named/elided lifetimes in 2021), though a 2021 body returning an unmentioned lifetime is accepted instead of emitting E0700.
- **`dyn Trait` limitations:** Trait upcasting (`&dyn Sub` to `&dyn Super`), by-value `self` calls on trait objects (including `Box<dyn FnOnce>`), coercing fn items/pointers to `dyn Fn`, and `impl Trait for dyn Other` are unsupported. Missing `= Self` default type parameters report E0107 instead of E0393; `trait T: Sized` (E0038) and bare `dyn 'a` (E0224) are not diagnosed; `dyn` types format as `dyn Tr` without generic arguments.
- **`fmt::Formatter` fields:** `f.spec` and `f.out` are accessible because `Formatter` is compiler-constructed and read by `std-lite` accessors (`rustc` rejects access with E0616).
