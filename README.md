# tinyrust

tinyrust compiles a subset of Rust for 32-bit machines. The compiler is small enough to run on an embedded system, where you can compile, link, and run a program locally. You can also cross-compile from macOS or Linux. The compiler itself is written in `no_std` Rust with `alloc`.

## What you can write

- **Language.** Structs, enums, pattern matching, references and slices, moves and borrowing, generics, traits, closures, and iterator chains. Supported trait features include associated types and dynamic dispatch through `dyn Trait`.
- **Library.** The bundled Rust library, std-lite, provides familiar types including `Vec`, `String`, `Box`, `Rc`, `RefCell`, `Option`, `Result`, `HashMap`, and `HashSet`. It includes formatting, file I/O, and Unix path operations using `Path` and `PathBuf`. [Library source](std/)
- **Threads.** Spawn and join threads, or use scoped threads to borrow local data. Share state with `Arc`, mutexes, condition variables, and atomics. [Scoped thread example](tests/run-pass/std_thread_scope.rs) · [Thread pool example](tests/run-pass/std_thread_pool.rs)
- **Systems code.** Unsized newtypes such as `Path` work. Programs can call C functions and pass pointers to `#[repr(C)]` structs, for example to give libc a buffer with the layout it expects. [Unsized newtype example](tests/run-pass/unsized_newtype.rs) · [C layout example](tests/run-pass/repr_c_ffi.rs)

**Limits.** User-defined `macro_rules!` macros, `i128`/`u128`, and async Rust are outside the subset. Built-in macros such as `println!` work. The standard library API is partial. The coverage audit records individual programs and their outcomes, and the language plan describes the supported forms of features such as closures and iterators. [Coverage audit](docs/coverage.md) · [Language details](docs/m6-plan.md)

Some accepted programs differ from rustc. For example, a caller can see the concrete type returned by `-> impl Trait`, iterating an array by value allocates, and panic columns can differ after wide characters. Trait upcasting and by-value calls on trait objects are unsupported. [Known differences from rustc](CONTRIBUTING.md#known-differences-from-rustc-accepted)

## Design goals

- **rustc is the authority.** rustc decides what valid Rust means. For the Rust that tinyrust accepts, the goal is the same behaviour as a rustc build: which programs compile, what they print, how they exit and where they panic. The output doesn't have to match rustc's in every detail. Anything outside the subset can still be built with rustc on a host.
- **Fit small machines.** Keep the compiler executable small and limit peak memory while compiling.
- **Safe by default.** Overflow checks are on (`-C overflow-checks=off` turns them off). The default edition is 2021, and `--edition 2024` is accepted.
- **Reuse existing tools.** tinyrust writes ELF objects and invokes an external linker according to the target's linker flavor. It supports a C compiler driver (`cc` by default), `ld.lld` and `rust-lld`.

[Compiler design and decisions](docs/rust-compiler-plan.md)

## Code generation targets

Thumb-2 is the first implemented backend. It emits little-endian Arm code with a soft-float ABI for statically linked musl Linux programs.

On a development host, select a target by triple (`--target NAME`) or supply a rustc target-spec file (`--target FILE.json`). The target supplies the compiler's target `cfg` values and linker settings. The default, `thumbv7em-unknown-linux-musleabi`, is tinyrust's built-in target. Its name is the LLVM triple. rustc has no built-in target with that name.

## Build and use

On the host, run these commands from the repository root with the pinned Rust toolchain (`rust-toolchain.toml`). This example compiles the supplied hello program to an Arm object using the embedded std-lite source.

```sh
./build.sh --host
target/release/tinyrust -Z std=source -c tests/run-pass/hello.rs -o hello.o
```

## Running the compiler on its target

A port is a crate that supplies a `Sys` implementation, allocator, entry point, linker script, default paths and a `Target`. The library's `small` feature reduces compiler size. The `stack-limit` feature enables stack checks for machines with a fixed stack.

## How a compile works

1. The lexer and parser turn source into syntax trees with source spans. [Syntax](src/syntax/)
2. Semantic analysis resolves names, checks types, and instantiates generic functions. [Semantic analysis](src/sema/)
3. The IR builder represents each function body as a control-flow graph. [Intermediate representation](src/ir/)
4. The borrow checker checks initialization, moves, and loans. Drop elaboration inserts the operations that destroy values. [Borrow checking](src/borrowck/)
5. The backend lowers the IR to Thumb-2 instructions, allocates registers, and writes a relocatable ELF object. [Code generation](src/codegen/)
6. The driver runs the target's linker on the object, compiled std-lite (`libstd.a`) and the C runtime (`librsrt.a`), producing a static Linux executable. [Driver](src/driver.rs) · [Targets](src/target.rs) · [Runtime ABI](runtime/rsrt.h)

## RP2350 port

The first and only port runs on a specific RP2350 board with a Cortex-M33, no MMU and a few MiB of PSRAM. This is where tinyrust is tested on real hardware. The port lives in rp2350-native-linux, which provides the `thumbv7em-atrans-linux-musleabi` target spec in `atrans/`. On the board, tinyrust compiles Rust source and invokes TinyCC to link an ATRANS executable. [Board port and SD card packaging](https://github.com/jvanderberg/rp2350-native-linux/tree/main/tinyrust-board)

To build the port against this tree, run `./build.sh --board`. Set `RP2350_LINUX` to the rp2350-native-linux checkout if it is outside the default location (the parent directory). The port's text budget is **768 KiB**.

The compiler processes function bodies individually so it can release their IR as it goes. The memory test budgets **2.5 MiB (2,560 KiB) peak** for compiling a small run-pass program of **200 source lines or fewer** to an object. It measures the board compiler under emulation and reports larger programs separately. [Memory test and measurement method](harness/memcheck.sh)

Larger programs compile too, given the memory. [mc-rs](https://github.com/jvanderberg/rp2350-native-linux/tree/main/extras/rust/mc), a roughly 6,700-line Rust file manager in the style of Midnight Commander, builds on the board in 36.7 seconds at a 3,108 KiB peak. tinyrust compiles a user crate as a whole, so a large program needs a free memory block of about that size.

## Testing

From the repository root, run:

```sh
cargo test               # compiler unit tests
std-tests/run.sh         # std-lite against Rust's standard library
harness/run.sh           # run-pass and borrow-checker comparisons
```

The native runner executes both compilers' output on the host with armrun, a Unicorn-based Arm Linux emulator. Run-pass compares output and exit or panic behavior against rustc's `armv7-unknown-linux-musleabi` build. The borrow-checker suite compares acceptance and diagnostics, recording cases where tinyrust misses an error. [Harness setup and test commands](harness/README.md)

The fuzzer generates programs and minimizes differences from rustc. The coverage suite uses small, named probes so you can look up a particular language feature or library method. [Differential fuzzer](harness/fuzz/README.md) · [Running coverage probes](tests/coverage/README.md)

## Working on tinyrust

The contributor guide covers the source layout, interfaces between the passes, install layout, conventions, and known differences from rustc. [CONTRIBUTING.md](CONTRIBUTING.md)

tinyrust is built by a team of AI agents with a shared backlog, a merge queue and rustc as the oracle. [How tinyrust is built](docs/process.md)
