# tinyrust

`tinyrust` is a self-hosting compiler for a practical subset of Rust targeting 32-bit Thumb-2 Linux (musl, soft-float, static binaries). It is written in `no_std` Rust with `alloc` and is small enough to compile, link, and run Rust programs directly on an RP2350 microcontroller, or cross-compile from macOS and Linux.

## Supported Rust subset

`tinyrust` targets the behavior of `rustc` (edition 2021 by default, with `--edition 2024` supported). Overflow checks are enabled by default and can be disabled with `-C overflow-checks=off`.

What works today:

- Core language: structs, enums, unions, tuples, arrays, slices, pattern matching (including guards, ranges, and slice patterns), references, moves, NLL borrow checking, drop elaboration, generics, traits, associated types, `dyn Trait`, closures, `for` loops, `const`/`static`, and `#[cfg]` / `--cfg`.
- Standard library (`std/`): `Vec`, `String`, `Box`, `Rc`, `Arc`, `Cell`, `RefCell`, `Cow`, `Option`, `Result`, `HashMap`, `HashSet`, `BTreeMap`, `BTreeSet`, `VecDeque`, `BinaryHeap`, `LinkedList`, iterators, formatting (`println!`, `format!`, `write!`), `std::io`, `std::fs`, `std::env`, Unix `Path`/`PathBuf`, and `alloc` re-exports.
- Concurrency: `std::thread::{spawn, Builder, scope, park, sleep}`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `Once`, `OnceLock`, `mpsc` channels, and 8/32-bit atomics (see [tests/run-pass/std_thread_scope.rs](tests/run-pass/std_thread_scope.rs) and [tests/run-pass/std_thread_pool.rs](tests/run-pass/std_thread_pool.rs)).
- FFI and layout: `extern "C"`, raw pointers, `#[repr(C)]`, `#[repr(transparent)]`, integer enum reprs, and unsized newtypes such as `Path` and `OsStr` (see [tests/run-pass/repr_c_ffi.rs](tests/run-pass/repr_c_ffi.rs) and [tests/run-pass/unsized_newtype.rs](tests/run-pass/unsized_newtype.rs)).

Outside the subset:

- User-defined `macro_rules!` and proc macros (built-in macros such as `println!`, `format!`, `vec!`, `assert!`, `matches!`, `cfg!`, `include_str!`, and `include_bytes!` are supported).
- `i128` / `u128` primitives and `async`/`await`.
- Trait upcasting and by-value calls on trait objects (`Box<dyn FnOnce>`).
- Full `std` parity; see [std/README.md](std/README.md) for what `std-lite` implements and [CONTRIBUTING.md#known-differences-from-rustc](CONTRIBUTING.md#known-differences-from-rustc) for intentional differences from `rustc`.

## Building and running

Requires the Rust toolchain pinned in `rust-toolchain.toml`:

```sh
./build.sh --host
target/release/tinyrust -Z std=source -c tests/run-pass/hello.rs -o hello.o
```

`tinyrust` emits relocatable 32-bit Thumb-2 ELF objects and invokes an external linker (`cc` by default, or `ld.lld`/`rust-lld` depending on the target spec) to link against `libstd.a` and the C runtime `librsrt.a`.

The built-in target is `thumbv7em-unknown-linux-musleabi` (an LLVM triple; `rustc` has no built-in target of that name). On a host, pass `--target NAME` or a `rustc` target-spec JSON file (`--target FILE.json`) to override target `cfg` values and linker flags.

## Self-hosting

`tinyrust` compiles itself via a single-crate Linux entry point in [src/selfhost.rs](src/selfhost.rs):

```sh
bash harness/bootstrap.sh
```

The bootstrap script runs three stages:

1. Builds Stage 0 with host `rustc`, plus `std.rmeta`, `libstd.a`, and `librsrt.a`.
2. Compiles `src/selfhost.rs` with Stage 0 into `stage1.o` and links the Thumb-2 `stage1` executable.
3. Runs `stage1` under `armrun` (or `qemu-arm` in CI) to compile `src/selfhost.rs` into `stage2.o` and verifies `stage1.o` and `stage2.o` are byte-for-byte identical.

## Compiler pipeline

1. **Syntax** ([src/syntax/](src/syntax/)): lexer, recursive-descent parser, arena-allocated AST, and string interner.
2. **Semantic analysis** ([src/sema/](src/sema/)): module loading, name resolution, type inference, trait solving, const evaluation, and monomorphization.
3. **IR** ([src/ir/](src/ir/)): control-flow graph IR builder, printer, and validator.
4. **Borrow checking** ([src/borrowck/](src/borrowck/)): initialization, moves, NLL loan checking, and drop elaboration.
5. **Codegen** ([src/codegen/](src/codegen/)): type layout, Thumb-2 instruction selection, register allocation, and ELF object emission.
6. **Driver and runtime** ([src/driver.rs](src/driver.rs), [src/target.rs](src/target.rs), [runtime/rsrt.h](runtime/rsrt.h)): CLI, `.rmeta` std loading, and invoking the linker.

Function bodies stream through IR construction, borrow checking, and lowering one at a time so peak memory stays bounded on small machines.

## RP2350 Linux port

The library crate is `no_std` + `alloc`; all OS interaction goes through the `Sys` trait in [src/sys.rs](src/sys.rs). Ports provide a `Sys` implementation, allocator, entry point, linker script, and `Target`, typically enabling the `small` and `stack-limit` Cargo features to trim binary size and enforce a fixed stack limit.

The `rp2350-native-linux` port (Cortex-M33, no MMU, a few MiB of PSRAM, TinyCC as linker) lives in [rp2350-native-linux/tinyrust-board](https://github.com/jvanderberg/rp2350-native-linux/tree/main/tinyrust-board). Build it against this checkout with:

```sh
./build.sh --rp2350-linux   # set RP2350_LINUX if the checkout isn't in ../
```

Size and memory budgets for `rp2350-native-linux`:

- Compiler `.text` budget: **768 KiB** (currently ~675 KiB with `rustc -Oz` + LTO).
- Small-program compile peak (200 lines or fewer, measured by [harness/memcheck.sh](harness/memcheck.sh)): **2,560 KiB**.
- Larger programs work when enough RAM is available; for example, [mc-rs](https://github.com/jvanderberg/rp2350-native-linux/tree/main/extras/rust/mc) (~6,700 lines) compiles on the RP2350 in 36.7 s at a 3,108 KiB peak.

## Testing and CI

```sh
cargo test                 # compiler unit and integration tests
bash std-tests/run.sh      # std-lite checked against Rust's std
bash harness/run.sh        # run-pass (652) and borrowck (1,495) differential suites
bash harness/bootstrap.sh  # 3-stage self-hosting bootstrap
```

The differential harness compares output, exit status, panic location, and borrow-checker diagnostics against `rustc` (`armv7-unknown-linux-musleabi`), executing Thumb-2 binaries under `armrun` (Unicorn) or `qemu-arm`. See [harness/README.md](harness/README.md) for setup details, [harness/fuzz/README.md](harness/fuzz/README.md) for the differential fuzzer, and [tests/coverage/README.md](tests/coverage/README.md) for the feature coverage probes.

GitHub Actions ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs four jobs on every push and PR: compiler tests + zero-warning `thumbv7m` library build, `std-tests` + borrowck corpus, the full LIR and v0 `run-pass` suites under `qemu-arm`, and the 3-stage self-hosting bootstrap.

## Contributing and design docs

See [CONTRIBUTING.md](CONTRIBUTING.md) for source layout, internal interfaces, install paths, and coding conventions. Earlier architecture notes and milestone plans live in [docs/](docs/).
