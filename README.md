# tinyrust

tinyrust compiles Rust programs directly on a Raspberry Pi RP2350 running [rp2350-native-linux](https://github.com/jvanderberg/rp2350-native-linux), a Linux port with no MMU. From the board's shell you can compile a source file, link it with the board's TinyCC linker, and run the resulting executable. The compiler targets the Cortex-M33 and works within a few MiB of PSRAM on a machine with no MMU.

The compiler is written in `no_std` Rust with `alloc`. It is a cross compiler: the same compiler runs on a development host (macOS or Linux) or on the board, and always emits 32-bit Thumb-2 code for Linux with static musl.

Targets are named and described as rustc names and describes them: a target triple, or a rustc target-spec JSON file (`--target thumbv7em-atrans-linux-musleabi.json`). The target gives the `cfg` values and the linker. The default is tinyrust's one built-in target, `thumbv7em-unknown-linux-musleabi`: static musl Linux on a Thumb-2 core, linked with `cc`. Its name is the LLVM triple; rustc itself has no built-in target of that name. The board's target, `thumbv7em-atrans-linux-musleabi`, and its spec live in rp2350-native-linux. tinyrust is 32-bit only, little-endian and soft-float, and refuses a spec it can't generate code for.

Design goals:

- **rustc is the authority.** rustc decides what valid Rust means. For the Rust that tinyrust accepts, the goal is the same behaviour as a rustc build: which programs compile, what they print, how they exit and where they panic. The output doesn't have to match rustc's in every detail. Anything outside the subset can still be built with rustc on a host.
- **Fit the board.** The compiler binary has a fixed code-size budget (768 KiB of text). Compiling a small program must stay within about 2.5 MiB of memory.
- **Safe by default.** Overflow checks are on (`-C overflow-checks=off` turns them off). The default edition is 2021, and `--edition 2024` is accepted.
- **Reuse existing tools.** tinyrust writes ELF objects and links them with the linker the target names: a C compiler's `cc` (TinyCC's on the board, the system's by default on a host), or `ld.lld` or `rust-lld` for a target spec that names one. It has no linker of its own.

[Compiler design and decisions](docs/rust-compiler-plan.md)

## What you can write

- **Language.** Structs, enums, pattern matching, references and slices, moves and borrowing, generics, traits, closures, and iterator chains. Supported trait features include associated types and dynamic dispatch through `dyn Trait`.
- **Library.** The bundled Rust library, std-lite, provides familiar types including `Vec`, `String`, `Box`, `Rc`, `RefCell`, `Option`, `Result`, `HashMap`, and `HashSet`. It includes formatting, file I/O, and Unix path operations using `Path` and `PathBuf`. [Library source](std/)
- **Systems code.** Unsized newtypes such as `Path` work. Programs can call C functions and pass pointers to `#[repr(C)]` structs, for example to give libc a buffer with the layout it expects. [Unsized newtype example](tests/run-pass/unsized_newtype.rs) · [C layout example](tests/run-pass/repr_c_ffi.rs)

**Limits.** User-defined `macro_rules!` macros, `i128`/`u128`, and async Rust are outside the subset. Built-in macros such as `println!` work. The standard library API is partial. Thread support is in progress. The coverage audit records individual programs and their outcomes, and the language plan describes the supported forms of features such as closures and iterators. [Coverage audit](docs/coverage.md) · [Language details](docs/m6-plan.md)

Some accepted programs differ from rustc. For example, a caller can see the concrete type returned by `-> impl Trait`, iterating an array by value allocates, and panic columns can differ after wide characters. Trait upcasting and by-value calls on trait objects are unsupported. [Known differences from rustc](CONTRIBUTING.md#known-differences-from-rustc-accepted)

## Build and use

On the host, run these commands from the repository root with the pinned Rust toolchain (`rust-toolchain.toml`). This example compiles the supplied hello program to an Arm object using the embedded std-lite source.

```sh
./build.sh --host
target/release/tinyrust -Z std=source -c tests/run-pass/hello.rs -o hello.o
```

The compiler itself needs only Rust. Linking, the board runtime and the differential harness also use parts of [rp2350-native-linux](https://github.com/jvanderberg/rp2350-native-linux): its TinyCC, the ATRANS checker and the board's sysroot. The harness finds that checkout through `RP2350_LINUX`, which defaults to the parent directory. rp2350-native-linux includes tinyrust as a submodule at `tinyrust/`, so a recursive clone of it needs no setting:

```sh
git clone --recurse-submodules https://github.com/jvanderberg/rp2350-native-linux
cd rp2350-native-linux/tinyrust
```

tinyrust runs on the board through a port: a small crate on tinyrust's library that supplies the system interface (raw Linux system calls), the allocator, the entry point and the ATRANS v3 link layout. The board's port is [`tinyrust-board/`](https://github.com/jvanderberg/rp2350-native-linux/tree/main/tinyrust-board) in rp2350-native-linux, with its packaging for the SD card. Here, `./build.sh --board` builds it against this tree (`harness/board-port.sh`) for the text-size and memory checks.

## How a compile works

1. The lexer and parser turn source into syntax trees with source spans. [Syntax](src/syntax/)
2. Semantic analysis resolves names, checks types, and instantiates generic functions. [Semantic analysis](src/sema/)
3. The IR builder represents each function body as a control-flow graph. [Intermediate representation](src/ir/)
4. The borrow checker checks initialization, moves, and loans. Drop elaboration inserts the operations that destroy values. [Borrow checking](src/borrowck/)
5. The backend lowers the IR to Thumb-2 instructions, allocates registers, and writes a relocatable ELF object. [Code generation](src/codegen/)
6. The driver runs the target's linker on the object, compiled std-lite (`libstd.a`) and the C runtime (`librsrt.a`), producing a static Linux executable (on the board, an ATRANS one). [Driver](src/driver.rs) · [Targets](src/target.rs) · [Runtime ABI](runtime/rsrt.h)

## Memory and program size

The compiler processes function bodies individually so it can release their IR as it goes. The memory test budgets **2.5 MiB (2,560 KiB) peak** for compiling a small run-pass program of **200 source lines or fewer** to an object. It measures the board compiler under emulation and reports larger programs separately. [Memory test and measurement method](harness/memcheck.sh)

Larger programs compile too, given the memory. [mc-rs](https://github.com/jvanderberg/rp2350-native-linux/tree/main/extras/rust/mc), a roughly 6,700-line Rust file manager in the style of Midnight Commander, builds on the board in 36.7 seconds at a 3,108 KiB peak. tinyrust compiles a user crate as a whole, so a large program needs a free memory block of about that size.

## Testing

From the repository root, run:

```sh
cargo test               # compiler unit tests
std-tests/run.sh         # std-lite against Rust's standard library
harness/run.sh           # run-pass and borrow-checker comparisons
```

For the differential suites, set up the native runner or Docker environment first. Run-pass compares program output and exit or panic behavior against a 32-bit Arm rustc build. The borrow-checker suite compares acceptance and diagnostics, recording cases where tinyrust misses an error. [Harness setup and test commands](harness/README.md)

The fuzzer generates programs and minimizes differences from rustc. The coverage suite uses small, named probes so you can look up a particular language feature or library method. [Differential fuzzer](harness/fuzz/README.md) · [Running coverage probes](tests/coverage/README.md)

## Working on tinyrust

The contributor guide covers the source layout, interfaces between the passes, install layout, conventions, and known differences from rustc. [CONTRIBUTING.md](CONTRIBUTING.md)

tinyrust is built by a team of AI agents with a shared backlog, a merge queue and rustc as the oracle. [How tinyrust is built](docs/process.md)
