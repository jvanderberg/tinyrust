# std-lite

`std-lite` is the standard library shipped with `tinyrust`. It is written in `tinyrust`'s own Rust subset and embedded into the host compiler (or precompiled into `std.rmeta` and `libstd.a` via `tinyrust -Z build-std`).

Each `NAME.rs` file defines `std::NAME` (modules reference each other via `super::`). `prelude.rs` is the implicit prelude, and `host/` is a `rustc`-only wrapper used by `std-tests/run.sh` to validate `std-lite` against Rust's standard library.

## Modules

| File | Contents |
| --- | --- |
| `array.rs` | `std::array::from_fn`, `TryFromSliceError` |
| `borrow.rs` | `Borrow`, `ToOwned`, `Cow<'a, B>` (`str` and `[T]` conversions, `Add`/`AddAssign`, `PartialEq`/`Ord`/`Hash`) |
| `boxed.rs` | `Box<T>` (`new`, `into_raw`, `from_raw`, `leak`, `Deref`/`DerefMut`) |
| `cell.rs` | `UnsafeCell`, `Cell`, `RefCell`, `Ref`, `RefMut`, `BorrowError`, `BorrowMutError` |
| `char.rs` | `std::char::{from_digit, from_u32, from_u32_unchecked, MAX, REPLACEMENT_CHARACTER}`, `FromStr for char`, `ParseCharError` |
| `collections.rs` | `HashMap` / `HashSet` (FNV-1a open addressing, `Entry`, `drain`, `retain`, set ops), `BTreeMap` / `BTreeSet` (sorted `Vec` backing, `Entry`, `range`, `extract_if`, set ops), `VecDeque`, `BinaryHeap` (`PeekMut`), `LinkedList` |
| `env.rs` | `args()`, `var`, `var_os`, `set_var`, `remove_var`, `VarError` |
| `error.rs` | `std::error::Error`, `From<E: Error>` / `From<String>` / `From<&str>` for `Box<dyn Error>`, impls for common std errors (`tinyrust`-only) |
| `f32.rs`, `f64.rs` | `consts::{PI, TAU, E, SQRT_2, LN_2, LN_10}` |
| `ffi.rs` | `OsStr` (unsized newtype over `[u8]`), `OsString`, `AsRef<OsStr>` |
| `fmt.rs` | `fmt::Write`, `Alignment`, `Formatter` accessors (`width`, `precision`, `fill`, `align`, flags), `debug_{struct,tuple,list,set,map}` builders (`tinyrust`-only) |
| `fs.rs` | `File`, `OpenOptions`, `read`, `read_to_string`, `write`, `remove_file`, `create_dir`, `remove_dir`, `read_dir` (`ReadDir`, `DirEntry`) |
| `hash.rs` | `Hash`, `Hasher`, `DefaultHasher` (FNV-1a 64-bit), core impls for primitives, slices, arrays, tuples (up to 4), and std types |
| `io.rs` | `Error`, `ErrorKind` (42 variants, Linux errno mapping), `Result`, `Read`, `BufRead`, `Write`, `BufReader`, `BufWriter`, `stdin`, `stdout`, `stderr`, `read_to_string` |
| `iter.rs` | `Iterator`, `DoubleEndedIterator`, `ExactSizeIterator`, `IntoIterator`, `FromIterator`, `Extend`, `Sum`, `Product`, standard adapters (`map`, `filter`, `flat_map`, `flatten`, `zip`, `chain`, `enumerate`, `peekable`, `fuse`, `cycle`, `scan`, `map_while`, `step_by`, `take`/`skip`, `rev`, `copied`/`cloned`, `try_fold`, `try_for_each`, `partition`, `unzip`, etc.), `once`, `empty`, `repeat`, `repeat_n`, `repeat_with`, `successors`, range types, `Bound`, `RangeBounds` |
| `marker.rs` | `PhantomData<T: ?Sized>` (`tinyrust`-only; host build re-exports `core::marker::PhantomData`) |
| `mem.rs` | `drop`, `replace`, `take`, `swap`, `size_of`, `align_of`, `forget` |
| `num.rs` | `IntExt`, `SignedExt`, `UnsignedExt` (checked/wrapping/saturating/overflowing arithmetic, bit ops, `ilog2`/`ilog10`, `isqrt`, `div_ceil`, `to_*_bytes`/`from_*_bytes`, `from_str_radix`), `FloatExt` (`abs`, `min`/`max`, `floor`/`ceil`/`round`/`trunc`, `to_bits`/`from_bits`, `powi`, libm math functions), `BoolExt` (`then`, `then_some`), `NonZeroU32`, `Wrapping<T>`, `FromStr` for ints and floats |
| `option.rs` | `Option<T>` (`unwrap`/`expect`, `map`/`and_then`/`or_else`, `is_some_and`/`is_none_or`, `flatten`, `transpose`, `copied`/`cloned`, `as_deref`/`as_deref_mut`, `IntoIterator`) |
| `path.rs` | Unix `Path` (unsized newtype over `OsStr`), `PathBuf`, `Component`, `Components`, `Display` |
| `prelude.rs` | `Box`, `Vec`, `String`, `Option`, `Result`, `drop`, `ToString`, `AsRef`/`AsMut`, `TryFrom`/`TryInto`, and the primitive/slice/str/bool extension traits |
| `ptr.rs` | `null`, `null_mut`, `copy_nonoverlapping`, `PtrExt` (`is_null`, `add`, `offset`, `sub`) |
| `rc.rs` | `Rc<T>` and `Weak<T>` (`new`, `clone`, `strong_count`, `weak_count`, `get_mut`, `make_mut`, `try_unwrap`, `downgrade`/`upgrade`) |
| `result.rs` | `Result<T, E>` (`unwrap`/`expect`, `map`/`and_then`/`or_else`, `is_ok_and`/`is_err_and`, `as_deref`/`as_deref_mut`, `IntoIterator`, `FromIterator<Result<A, E>>`) |
| `slice.rs` | `SliceExt`, `ArrayExt`, `ArrayMapExt`, `SliceCloneExt`, `SliceCopyExt`, `SlicePartialOrdExt`, `StrJoinExt`, `SliceConcatExt`, `from_raw_parts{,_mut}`, `from_ref`/`from_mut`, `TryFrom<&[T]>` for `[T; N]` and `&[T; N]`, sorting (`sort_by`, `sort_by_key`, `sort_unstable*`), `binary_search*`, `partition_point`, `chunks*`, `windows`, `split`/`rsplit`/`splitn`, `rotate_left`/`rotate_right`, `copy_within` |
| `str.rs` | `StrExt` (`get`, `is_char_boundary`, `starts_with`/`ends_with`, `find`/`rfind`/`contains`, `trim*`, `split*`, `matches`/`match_indices`, `replacen`, ASCII & Unicode case conversion, `escape_default`), `CharExt`, `U8Ext`, `SliceAsciiExt`, `FromStr for bool` |
| `string.rs` | `String` (`{ptr, cap, len}`), `Deref`/`DerefMut` to `str`, `from_utf8_lossy`, `ToString`, `From` impls |
| `sync.rs` | `atomic` (`AtomicBool`, `AtomicU8`/`I8`, `AtomicU32`/`I32`, `AtomicUsize`/`Isize`, `AtomicPtr<T>`, `fence`, `compiler_fence`), `Arc`/`Weak`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `Once`, `OnceLock`, `mpsc::{channel, sync_channel}` |
| `thread.rs` | `spawn`, `Builder`, `JoinHandle`, `scope` (`Scope<'env>`, `ScopedJoinHandle`), `current`, `Thread`, `ThreadId`, `park`/`park_timeout`, `sleep`, `yield_now` |
| `time.rs` | `Duration` (arithmetic, `Debug` decimal formatting, `as_secs_f64`/`f32`; no `Instant` or `SystemTime`) |
| `vec.rs` | `Vec<T>` (`{ptr, cap, len}`), standard mutation/resizing (`resize`, `resize_with`, `extend_from_within`, `drain`, `splice`, `retain*`, `dedup*`, `split_off`, `shrink_to*`), `IntoIter`, `FromIterator`, `Extend`, `TryFrom<Vec<T>> for [T; N]` |
| `host/` | `rustc`-only crate wrapper (`stdlite`) mapping compiler intrinsics and core traits for `std-tests/run.sh` |

## Compiler hooks and `std::intrinsics`

`std-lite` relies on a private `std::intrinsics` module provided by the compiler (not nameable from user code) and mapped by `host/intrinsics.rs` under `rustc`:

| Intrinsic | Purpose |
| --- | --- |
| `size_of<T>()`, `align_of<T>()`, `needs_drop<T>()` | Compile-time type layout and drop-glue queries |
| `size_of_val<T: ?Sized>(v)`, `align_of_val<T: ?Sized>(v)` | Dynamic size/alignment for sized types, slices, `str`, and unsized structs |
| `ptr_add<T>(p, n)`, `ptr_read<T>(p)`, `ptr_write<T>(p, v)`, `forget<T>(v)` | Raw pointer offset, move-out load, non-dropping store, and leak |
| `slice_from_raw_parts{,_mut}`, `str_from_utf8_unchecked`, `char_from_u32_unchecked` | Fat-pointer construction and unchecked conversions |
| `rs_alloc`, `rs_realloc`, `rs_dealloc` | Runtime allocator bindings (`runtime/rsrt.h`) |
| `panic_str`, `panic_bounds`, `panic_unwrap_none`, `panic_unwrap_err`, `panic_unwrap_err_ok`, `panic_expect_err` | Runtime panic entry points (inherit caller location inside `#[track_caller]`) |

Additional compiler-known bindings:

- `Option` and `Result` lang items bind directly to `option.rs` and `result.rs` (the `None`/`Some` and `Ok`/`Err` variant order must stay intact).
- `*b` on `Box<T>` is built into the compiler so `Box`'s `Deref` impl does not recurse; `Vec` and `String` use normal `Deref`/`Index` dispatch.
- `Display`/`Debug` for `String`, `Debug` for `Vec<T>`, and `Display`/`Debug` for `Box<T>` are compiler-known.
- `std::fmt`, `std::clone`, `std::cmp`, `std::ops`, `std::default`, and `std::convert` are built-in trait modules whose impls live here.

## Notable differences from Rust's `std`

- **Behavior target:** `std-lite` follows `rustc` 1.97 behavior closely, including `Vec` growth strategy, iterator laziness and call counts, drop order, and `#[track_caller]` panic locations.
- **Hashing & collections:** `HashMap`/`HashSet` use FNV-1a and open addressing (different iteration order, no `capacity()`). `BTreeMap`/`BTreeSet` are backed by a sorted `Vec`. `sort_unstable*` delegates to the stable sort (matching `rustc`'s comparisons up to 20 elements; equal-element order past 20 may differ from `ipnsort`).
- **Concurrency:** No unwinding, so mutexes and rwlocks are never poisoned. Timed waits on `Condvar`/`mpsc` have no `Instant` clock, so a spurious wakeup restarts the timeout. 16- and 64-bit atomics are not implemented; `AtomicPtr<T>` is 32-bit.
- **Panic locations:** Panics that `rustc` reports inside `core` (e.g. `pow`/`abs` overflow, invalid radix) report `std-lite`'s location; `#[track_caller]` methods (`unwrap`, `expect`, `split_at`, `Vec` indexing, etc.) report the caller's `LINE:COL`.
- **`Range<u64>` / `Range<i64>`:** Implement `ExactSizeIterator` on 32-bit targets (whereas `rustc` omits `ExactSizeIterator` for 64-bit ranges on 32-bit targets).
- **Scoped threads:** `thread::scope` uses a single lifetime (`Scope<'env>`).

## Testing on the host

`bash std-tests/run.sh` builds `std/host/lib.rs` as the `stdlite` crate under the pinned `rustc` and runs two sets of checks:

1. **Differential `std_*.rs` programs** (`tests/run-pass/std_*.rs` and `std-tests/*.rs`): compiled once against real `std` and once against `stdlite`, comparing stdout, exit status, panic `LINE:COL`/message, and checking for heap leaks or bad frees.
2. **Host property checks** (`std-tests/host/*.rs`): invoke `std-lite` methods directly by trait path against `core`/`std` across large test matrices (`iter_check`, `closure_check`, `num_check`, `float_check`, `str_check`, `hash_check`, `btree_check`, `io_check`, `rc_check`, etc.).

Test directives supported by `std-tests/run.sh`: `//@ std-lite: oracle-only` (only builds/runs the oracle when method syntax would hit `core`) and `//@ std-lite: 32-bit-only` (skipped on 64-bit host).
