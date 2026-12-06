//! The target: what tinyrust compiles for, as rustc describes it with a
//! target triple and its target-spec JSON
//! (`rustc -Z unstable-options --print target-spec-json`). It gives the
//! `cfg` values (`target_os`, `unix`, ...) and how to link. Code
//! generation is the Thumb-2 backend's for every target; tinyrust is
//! 32-bit only.
//!
//! A port (a binary that runs tinyrust, such as the board's) builds its
//! [`Target`] as a `static`. The host binary picks a built-in one by name
//! or reads a target-spec JSON file ([`parse_json`]).

use alloc::{string::String, vec::Vec};
use core::sync::atomic::{AtomicPtr, Ordering};

/// How the linker is called. A small build (a port's) links with a cc
/// only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkerFlavor {
    /// A C compiler driver (`cc`, TinyCC's; rustc's `gcc`/`gnu-cc`, and
    /// `gnu-lld-cc` with `-fuse-ld=lld`): `PRE.. -o OUT OBJ.. LIBS
    /// POST..`. It brings the C runtime objects and libc itself.
    Cc,
    /// `ld.lld` or `rust-lld` (rustc's `ld.lld`/`gnu-lld`): the target's
    /// link args name the layout, the C runtime objects and libgcc;
    /// tinyrust adds `-static` and `-lc`.
    Lld,
}

#[derive(Debug)]
pub struct Target<'a> {
    /// The target triple ("thumbv7em-atrans-linux-musleabi"); the runtime
    /// directory has a subdirectory of this name.
    pub name: &'a str,
    /// cfg `target_arch`
    pub arch: &'a str,
    /// cfg `target_os`
    pub os: &'a str,
    /// cfg `target_env`
    pub env: &'a str,
    /// cfg `target_vendor`
    pub vendor: &'a str,
    /// cfg `target_endian`
    pub endian: &'a str,
    /// cfg `target_pointer_width`: 32 (tinyrust is 32-bit only)
    pub pointer_width: u32,
    /// cfg `target_family`, and each one a cfg word (`unix`)
    pub family: &'a [&'a str],
    /// The program that links.
    pub linker: &'a str,
    pub linker_flavor: LinkerFlavor,
    /// Linker arguments before the objects (the spec's `pre-link-args`
    /// for the flavor, then its `pre-link-objects`), for either flavor. A
    /// bare `X.o` among them and [`Target::post_link_args`] is looked
    /// for in their `-L` directories, then the runtime directory (a
    /// small build passes them as given).
    pub pre_link_args: &'a [&'a str],
    /// Linker arguments after the libraries (`late-link-args`,
    /// `post-link-objects`, `post-link-args`).
    pub post_link_args: &'a [&'a str],
}

/// Static musl Linux on a Cortex-M class core, Thumb-2 and soft-float,
/// linked with the system's `cc`. tinyrust's own built-in target: the
/// name is the LLVM triple (rustc has no built-in target of this name;
/// a rustc build for it takes a target-spec JSON file).
pub static THUMBV7EM_UNKNOWN_LINUX_MUSLEABI: Target<'static> = Target {
    name: "thumbv7em-unknown-linux-musleabi",
    arch: "arm",
    os: "linux",
    env: "musl",
    vendor: "unknown",
    endian: "little",
    pointer_width: 32,
    family: &["unix"],
    linker: "cc",
    linker_flavor: LinkerFlavor::Cc,
    pre_link_args: &[],
    post_link_args: &[],
};

/// The built-in targets, for `--target NAME`.
pub static BUILTIN: &[&Target<'static>] = &[&THUMBV7EM_UNKNOWN_LINUX_MUSLEABI];

pub fn builtin(name: &str) -> Option<&'static Target<'static>> {
    BUILTIN.iter().copied().find(|t| t.name == name)
}

/// The target of this run: one per process, set by the driver.
static CURRENT: AtomicPtr<Target<'static>> = AtomicPtr::new(core::ptr::null_mut());

pub fn set(t: &'static Target<'static>) {
    CURRENT.store(t as *const Target as *mut Target, Ordering::Release);
}

/// The target [`set`] gave; the generic Linux one before that (tests).
pub fn current() -> &'static Target<'static> {
    let p = CURRENT.load(Ordering::Acquire);
    if p.is_null() {
        &THUMBV7EM_UNKNOWN_LINUX_MUSLEABI
    } else {
        unsafe { &*p }
    }
}

/// Extra `--cfg` predicates for the current compile (`NAME` or `NAME="VAL"`).
///
/// Under `#[cfg(test)]`, stored in a `thread_local!` stack so parallel unit
/// tests never observe each other's flags. Otherwise guarded by a spinlock
/// with an atomic active counter so readers take no lock in the common case
/// and never race with `push_cfgs` / `CfgGuard::drop` (even out-of-order).
type CfgList = Vec<(String, Option<String>)>;

#[cfg(test)]
mod extra_cfgs {
    use super::CfgList;
    use alloc::vec::Vec;
    use core::cell::RefCell;

    std::thread_local! {
        static NEXT_ID: RefCell<u64> = const { RefCell::new(1) };
        static STACK: RefCell<Vec<(u64, CfgList)>> = const { RefCell::new(Vec::new()) };
    }

    pub fn push(v: CfgList) -> u64 {
        let id = NEXT_ID.with(|n| {
            let mut n = n.borrow_mut();
            let id = *n;
            *n += 1;
            id
        });
        STACK.with(|s| s.borrow_mut().push((id, v)));
        id
    }

    pub fn pop(id: u64) {
        STACK.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(pos) = s.iter().rposition(|(k, _)| *k == id) {
                s.remove(pos);
            }
        });
    }

    pub fn has_word(name: &[u8]) -> bool {
        STACK.with(|s| {
            s.borrow()
                .last()
                .is_some_and(|(_, v)| v.iter().any(|(k, val)| val.is_none() && k.as_bytes() == name))
        })
    }

    pub fn has_value(name: &[u8], value: &[u8]) -> bool {
        STACK.with(|s| {
            s.borrow()
                .last()
                .is_some_and(|(_, v)| v.iter().any(|(k, val)| k.as_bytes() == name && val.as_deref().map(str::as_bytes) == Some(value)))
        })
    }
}

#[cfg(not(test))]
mod extra_cfgs {
    use super::{AtomicPtr, CfgList, Ordering};
    use alloc::{boxed::Box, vec::Vec};
    use core::sync::atomic::{AtomicBool, AtomicUsize};

    static LOCK: AtomicBool = AtomicBool::new(false);
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
    static STACK: AtomicPtr<Vec<(u64, CfgList)>> = AtomicPtr::new(core::ptr::null_mut());

    struct Unlock;
    impl Drop for Unlock {
        fn drop(&mut self) {
            LOCK.store(false, Ordering::Release);
        }
    }

    fn with_stack<R>(create: bool, f: impl FnOnce(Option<&mut Vec<(u64, CfgList)>>) -> R) -> R {
        while LOCK.swap(true, Ordering::Acquire) {}
        let _unlock = Unlock;
        let mut p = STACK.load(Ordering::Relaxed);
        if p.is_null() && create {
            p = Box::into_raw(Box::new(Vec::new()));
            STACK.store(p, Ordering::Relaxed);
        }
        if p.is_null() {
            f(None)
        } else {
            f(Some(unsafe { &mut *p }))
        }
    }

    pub fn push(v: CfgList) -> u64 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) as u64;
        with_stack(true, |s| {
            if let Some(s) = s {
                s.push((id, v));
                ACTIVE.fetch_add(1, Ordering::Release);
            }
        });
        id
    }

    pub fn pop(id: u64) {
        with_stack(false, |s| {
            if let Some(s) = s {
                if let Some(pos) = s.iter().rposition(|(k, _)| *k == id) {
                    s.remove(pos);
                    ACTIVE.fetch_sub(1, Ordering::Release);
                }
            }
        });
    }

    pub fn has_word(name: &[u8]) -> bool {
        if ACTIVE.load(Ordering::Acquire) == 0 {
            return false;
        }
        with_stack(false, |s| {
            s.and_then(|s| s.last())
                .is_some_and(|(_, v)| v.iter().any(|(k, val)| val.is_none() && k.as_bytes() == name))
        })
    }

    pub fn has_value(name: &[u8], value: &[u8]) -> bool {
        if ACTIVE.load(Ordering::Acquire) == 0 {
            return false;
        }
        with_stack(false, |s| {
            s.and_then(|s| s.last())
                .is_some_and(|(_, v)| v.iter().any(|(k, val)| k.as_bytes() == name && val.as_deref().map(str::as_bytes) == Some(value)))
        })
    }
}

/// Set the extra `--cfg` predicates for this compile; drop the guard to restore.
pub struct CfgGuard {
    id: u64,
}

impl Drop for CfgGuard {
    fn drop(&mut self) {
        extra_cfgs::pop(self.id);
    }
}

pub fn push_cfgs(specs: &[&str]) -> CfgGuard {
    let mut v = Vec::with_capacity(specs.len());
    for &s in specs {
        if let Some(p) = s.find('=') {
            let k = s[..p].trim();
            let mut val = s[p + 1..].trim();
            if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
                val = &val[1..val.len() - 1];
            }
            v.push((String::from(k), Some(String::from(val))));
        } else {
            v.push((String::from(s.trim()), None));
        }
    }
    CfgGuard { id: extra_cfgs::push(v) }
}

/// Whether `cfg(NAME)` was given on the command line (`--cfg NAME`).
pub fn extra_cfg_word(name: &[u8]) -> bool {
    extra_cfgs::has_word(name)
}

/// Whether `cfg(NAME = "VALUE")` was given on the command line (`--cfg NAME="VALUE"`).
pub fn extra_cfg_value(name: &[u8], value: &[u8]) -> bool {
    extra_cfgs::has_value(name, value)
}

impl Target<'_> {
    /// Whether `cfg(NAME = "VALUE")` holds; `value` is without its quotes.
    pub fn cfg_value(&self, name: &[u8], value: &[u8]) -> bool {
        let want = match name {
            b"target_os" => self.os,
            b"target_arch" => self.arch,
            b"target_env" => self.env,
            b"target_vendor" => self.vendor,
            b"target_endian" => self.endian,
            b"target_family" => return self.family.iter().any(|f| f.as_bytes() == value),
            b"target_pointer_width" => {
                let mut n = 0u32;
                for &b in value {
                    if !b.is_ascii_digit() {
                        return false;
                    }
                    n = n.wrapping_mul(10).wrapping_add((b - b'0') as u32);
                }
                return !value.is_empty() && n == self.pointer_width;
            }
            _ => return false,
        };
        want.as_bytes() == value
    }

    /// Whether `cfg(NAME)` holds for a target word (`unix`).
    pub fn cfg_word(&self, name: &[u8]) -> bool {
        self.family.iter().any(|f| f.as_bytes() == name)
    }
}

/// The linker flavors a spec's flavor-keyed args can name, by what they
/// mean: rustc's old and new names for one flavor are the same.
#[cfg(not(feature = "small"))]
fn flavor_class(f: &str) -> Option<u8> {
    match f {
        "gcc" | "gnu-cc" => Some(0),
        "gnu-lld-cc" => Some(1),
        "ld.lld" | "gnu-lld" => Some(2),
        _ => None,
    }
}

/// A target read from a target-spec JSON file, for the host binary: its
/// strings leak (one target per process). Specs whose code tinyrust
/// can't generate are refused: not a little-endian 32-bit Thumb-2 core
/// (`llvm-target` thumbv7*, armv7* or thumbv8m.main*, with hardware
/// divide), or a hard-float ABI. The `*-self-contained` crt objects are
/// not used (tinyrust ships none).
#[cfg(not(feature = "small"))]
pub fn parse_json(name: &str, text: &str) -> Result<&'static Target<'static>, String> {
    let v = json::parse(text)?;
    let obj = v.obj().ok_or_else(|| String::from("a target spec is a JSON object"))?;
    // a repeated key: the last (as rustc's JSON map)
    let get = |k: &str| obj.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v);
    let s = |k: &str, d: &str| -> Result<&'static str, String> {
        match get(k) {
            None => Ok(leak(String::from(d))),
            Some(json::Value::Str(x)) => Ok(leak(x.clone())),
            Some(_) => Err(alloc::format!("`{k}` is not a string")),
        }
    };
    let arch = s("arch", "")?;
    if arch != "arm" {
        return Err(alloc::format!("arch `{arch}`: tinyrust generates Thumb-2 code (arch `arm`) only"));
    }
    let llvm = s("llvm-target", "")?;
    if !["thumbv7", "armv7", "thumbv8m.main"].iter().any(|p| llvm.starts_with(p)) {
        return Err(alloc::format!("llvm-target `{llvm}`: tinyrust's code needs a Thumb-2 core (thumbv7*, armv7*, thumbv8m.main*)"));
    }
    let pointer_width = match get("target-pointer-width") {
        Some(json::Value::Num(n)) if (*n as u32) as f64 == *n => *n as u32,
        Some(json::Value::Str(x)) => x.parse().map_err(|_| String::from("bad `target-pointer-width`"))?,
        None => 32,
        Some(_) => return Err(String::from("bad `target-pointer-width`")),
    };
    if pointer_width != 32 {
        return Err(alloc::format!("target-pointer-width {pointer_width}: tinyrust is 32-bit only"));
    }
    let endian = s("target-endian", "little")?;
    if endian != "little" {
        return Err(alloc::format!("target-endian `{endian}`: tinyrust's code is little-endian"));
    }
    if s("llvm-floatabi", "")? == "hard" || s("abi", "")?.ends_with("hf") {
        return Err(String::from("a hard-float ABI: tinyrust's code is soft-float"));
    }
    let flavor_name = s("linker-flavor", "gcc")?;
    let Some(class) = flavor_class(flavor_name) else {
        return Err(alloc::format!("linker-flavor `{flavor_name}` is not supported (gcc, gnu-cc, gnu-lld-cc, ld.lld or gnu-lld)"));
    };
    let linker_flavor = if class == 2 { LinkerFlavor::Lld } else { LinkerFlavor::Cc };
    let family = match get("target-family") {
        Some(json::Value::Arr(xs)) => xs.iter().filter_map(|x| x.str().map(|s| leak(String::from(s)))).collect(),
        Some(json::Value::Str(x)) => alloc::vec![leak(x.clone())],
        _ => Vec::new(),
    };
    // `pre-link-args` and friends: {flavor: [args]}; the objects:
    // {link-output-kind: [files]}, of which a static executable's
    let by_flavor = |k: &str, out: &mut Vec<&'static str>| {
        if let Some(json::Value::Obj(m)) = get(k) {
            for (f, a) in m {
                if flavor_class(f) == Some(class) {
                    push_strs(a, out);
                }
            }
        }
    };
    let objects = |k: &str, out: &mut Vec<&'static str>| {
        if let Some(json::Value::Obj(m)) = get(k) {
            for (kind, a) in m {
                if kind == "static-nopic-exe" {
                    push_strs(a, out);
                }
            }
        }
    };
    let mut pre = Vec::new();
    if class == 1 {
        // gnu-lld-cc: a cc that links with lld
        pre.push("-fuse-ld=lld");
    }
    by_flavor("pre-link-args", &mut pre);
    objects("pre-link-objects", &mut pre);
    let mut post = Vec::new();
    by_flavor("late-link-args", &mut post);
    by_flavor("late-link-args-static", &mut post);
    objects("post-link-objects", &mut post);
    by_flavor("post-link-args", &mut post);
    let t = Target {
        name: leak(String::from(name)),
        arch,
        os: s("os", "none")?,
        env: s("env", "")?,
        vendor: s("vendor", "unknown")?,
        endian,
        pointer_width,
        family: alloc::vec::Vec::leak(family),
        linker: s("linker", if linker_flavor == LinkerFlavor::Lld { "rust-lld" } else { "cc" })?,
        linker_flavor,
        pre_link_args: alloc::vec::Vec::leak(pre),
        post_link_args: alloc::vec::Vec::leak(post),
    };
    Ok(alloc::boxed::Box::leak(alloc::boxed::Box::new(t)))
}

#[cfg(not(feature = "small"))]
fn leak(s: String) -> &'static str {
    String::leak(s)
}

#[cfg(not(feature = "small"))]
fn push_strs(a: &json::Value, out: &mut Vec<&'static str>) {
    if let json::Value::Arr(xs) = a {
        out.extend(xs.iter().filter_map(|x| x.str().map(|s| leak(String::from(s)))));
    }
}

/// Enough JSON for a target spec.
#[cfg(not(feature = "small"))]
mod json {
    use alloc::string::String;
    use alloc::vec::Vec;

    pub enum Value {
        Null,
        Bool,
        Num(f64),
        Str(String),
        Arr(Vec<Value>),
        Obj(Vec<(String, Value)>),
    }

    impl Value {
        pub fn obj(&self) -> Option<&[(String, Value)]> {
            match self {
                Value::Obj(m) => Some(m),
                _ => None,
            }
        }

        pub fn str(&self) -> Option<&str> {
            match self {
                Value::Str(s) => Some(s),
                _ => None,
            }
        }
    }

    pub fn parse(text: &str) -> Result<Value, String> {
        let mut p = P { b: text.as_bytes(), i: 0, depth: 0 };
        let v = p.value()?;
        p.ws();
        if p.i != p.b.len() {
            return Err(p.err("trailing text"));
        }
        Ok(v)
    }

    struct P<'a> {
        b: &'a [u8],
        i: usize,
        /// arrays and objects open (a spec nests three deep)
        depth: u32,
    }

    impl P<'_> {
        fn err(&self, what: &str) -> String {
            alloc::format!("bad JSON at byte {}: {what}", self.i)
        }

        fn ws(&mut self) {
            while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            }
        }

        fn eat(&mut self, c: u8) -> bool {
            self.ws();
            if self.b.get(self.i) == Some(&c) {
                self.i += 1;
                true
            } else {
                false
            }
        }

        fn word(&mut self, w: &str, v: Value) -> Result<Value, String> {
            if self.b[self.i..].starts_with(w.as_bytes()) {
                self.i += w.len();
                Ok(v)
            } else {
                Err(self.err("unexpected character"))
            }
        }

        fn value(&mut self) -> Result<Value, String> {
            if self.depth == 64 {
                return Err(self.err("nested too deep"));
            }
            self.depth += 1;
            let v = self.value1();
            self.depth -= 1;
            v
        }

        fn value1(&mut self) -> Result<Value, String> {
            self.ws();
            match self.b.get(self.i) {
                Some(b'{') => {
                    self.i += 1;
                    let mut m = Vec::new();
                    if self.eat(b'}') {
                        return Ok(Value::Obj(m));
                    }
                    loop {
                        self.ws();
                        let k = self.string()?;
                        if !self.eat(b':') {
                            return Err(self.err("expected `:`"));
                        }
                        m.push((k, self.value()?));
                        if self.eat(b'}') {
                            return Ok(Value::Obj(m));
                        }
                        if !self.eat(b',') {
                            return Err(self.err("expected `,` or `}`"));
                        }
                    }
                }
                Some(b'[') => {
                    self.i += 1;
                    let mut xs = Vec::new();
                    if self.eat(b']') {
                        return Ok(Value::Arr(xs));
                    }
                    loop {
                        xs.push(self.value()?);
                        if self.eat(b']') {
                            return Ok(Value::Arr(xs));
                        }
                        if !self.eat(b',') {
                            return Err(self.err("expected `,` or `]`"));
                        }
                    }
                }
                Some(b'"') => Ok(Value::Str(self.string()?)),
                Some(b't') => self.word("true", Value::Bool),
                Some(b'f') => self.word("false", Value::Bool),
                Some(b'n') => self.word("null", Value::Null),
                Some(c) if *c == b'-' || c.is_ascii_digit() => {
                    let s = self.i;
                    while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        self.i += 1;
                    }
                    let t = core::str::from_utf8(&self.b[s..self.i]).unwrap_or("");
                    t.parse().map(Value::Num).map_err(|_| self.err("bad number"))
                }
                _ => Err(self.err("expected a value")),
            }
        }

        fn string(&mut self) -> Result<String, String> {
            if self.b.get(self.i) != Some(&b'"') {
                return Err(self.err("expected a string"));
            }
            self.i += 1;
            let mut out = Vec::new();
            loop {
                let Some(&c) = self.b.get(self.i) else {
                    return Err(self.err("unterminated string"));
                };
                self.i += 1;
                match c {
                    b'"' => break,
                    b'\\' => {
                        let Some(&e) = self.b.get(self.i) else {
                            return Err(self.err("unterminated string"));
                        };
                        self.i += 1;
                        match e {
                            b'n' => out.push(b'\n'),
                            b't' => out.push(b'\t'),
                            b'r' => out.push(b'\r'),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            b'"' | b'\\' | b'/' => out.push(e),
                            b'u' => {
                                let mut u = self.hex4()?;
                                // a surrogate pair: two escapes
                                if (0xD800..0xDC00).contains(&u) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    if (0xDC00..0xE000).contains(&lo) {
                                        u = 0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00);
                                    }
                                }
                                let Some(ch) = char::from_u32(u) else {
                                    return Err(self.err("bad \\u escape"));
                                };
                                let mut buf = [0; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            }
                            _ => return Err(self.err("bad escape")),
                        }
                    }
                    0..0x20 => return Err(self.err("a control character in a string")),
                    _ => out.push(c),
                }
            }
            String::from_utf8(out).map_err(|_| self.err("not UTF-8"))
        }

        /// The 4 hex digits of a `\u` escape.
        fn hex4(&mut self) -> Result<u32, String> {
            let mut u = 0;
            for _ in 0..4 {
                let d = self.b.get(self.i).and_then(|&c| (c as char).to_digit(16)).ok_or_else(|| self.err("bad \\u escape"))?;
                u = u * 16 + d;
                self.i += 1;
            }
            Ok(u)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_values() {
        let t = &THUMBV7EM_UNKNOWN_LINUX_MUSLEABI;
        assert!(t.cfg_value(b"target_os", b"linux"));
        assert!(t.cfg_value(b"target_pointer_width", b"32"));
        assert!(!t.cfg_value(b"target_pointer_width", b"64"));
        assert!(t.cfg_value(b"target_family", b"unix"));
        assert!(t.cfg_value(b"target_vendor", b"unknown"));
        assert!(!t.cfg_value(b"target_vendor", b"atrans"));
        assert!(t.cfg_word(b"unix"));
        assert!(!t.cfg_word(b"windows"));
    }

    #[test]
    fn spec_json() {
        let spec = r#"{"abi":"eabi","arch":"arm","env":"musl","os":"linux","vendor":"atrans","llvm-target":"thumbv7em-unknown-linux-musleabi",
            "target-family":["unix"],"target-pointer-width":32,"linker":"rust-lld","linker-flavor":"gnu-lld",
            "pre-link-args":{"gnu-lld":["-zmax-page-size=4096"]},
            "pre-link-objects":{"static-nopic-exe":["crt1.o","crti.o"],"dynamic-pic-exe":["Scrt1.o"]},
            "post-link-objects":{"static-nopic-exe":["crtn.o"]},
            "late-link-args":{"ld.lld":["-lgcc"]},"features":"+thumb-mode,+soft-float","x":[1,2.5,null,true,"aé\n\u00e9\ud83d\ude00\/"]}"#;
        let t = parse_json("thumbv7em-atrans-linux-musleabi", spec).unwrap();
        assert_eq!(t.vendor, "atrans");
        assert_eq!(t.endian, "little");
        assert_eq!(t.linker_flavor, LinkerFlavor::Lld);
        assert_eq!(t.pre_link_args, &["-zmax-page-size=4096", "crt1.o", "crti.o"]);
        assert_eq!(t.post_link_args, &["-lgcc", "crtn.o"]);
        assert!(parse_json("x", r#"{"arch":"x86","target-pointer-width":32}"#).is_err());
        let arm = |rest: &str| parse_json("x", &alloc::format!(r#"{{"arch":"arm","llvm-target":"thumbv7m-none-eabi"{rest}}}"#));
        assert!(arm("").is_ok());
        assert!(arm(r#","target-pointer-width":"64""#).is_err());
        assert!(arm(r#","target-pointer-width":32.5"#).is_err());
        // code tinyrust can't generate: big-endian, hard-float, no Thumb-2
        assert!(arm(r#","target-endian":"big""#).is_err());
        assert!(arm(r#","llvm-floatabi":"hard""#).is_err());
        assert!(arm(r#","abi":"eabihf""#).is_err());
        assert!(parse_json("x", r#"{"arch":"arm","llvm-target":"thumbv6m-none-eabi"}"#).is_err());
        // the last of a repeated key
        assert_eq!(arm(r#","os":"none","os":"linux""#).unwrap().os, "linux");
        // flavors: a cc's args around the objects, gnu-lld-cc's -fuse-ld;
        // the old and new names of one flavor's keys
        let t = arm(r#","linker-flavor":"gnu-cc","pre-link-args":{"gcc":["-nostartfiles"],"gnu-lld":["-zx"]},"post-link-args":{"gnu-cc":["-lextra"]}"#).unwrap();
        assert_eq!((t.linker_flavor, t.linker, t.pre_link_args, t.post_link_args), (LinkerFlavor::Cc, "cc", &["-nostartfiles"][..], &["-lextra"][..]));
        let t = arm(r#","linker-flavor":"gnu-lld-cc","pre-link-args":{"gnu-lld-cc":["-Wl,-zx"],"gnu-lld":["-zy"]}"#).unwrap();
        assert_eq!((t.linker_flavor, t.linker, t.pre_link_args), (LinkerFlavor::Cc, "cc", &["-fuse-ld=lld", "-Wl,-zx"][..]));
        let t = arm(r#","linker-flavor":"gnu-lld","pre-link-args":{"ld.lld":["-zx"]}"#).unwrap();
        assert_eq!((t.linker_flavor, t.linker, t.pre_link_args), (LinkerFlavor::Lld, "rust-lld", &["-zx"][..]));
    }

    #[test]
    fn json_errors() {
        for bad in [r#"{"a":"\q"}"#, "{\"a\":\"\t\"}", r#"{"a":"\u12"}"#, r#"{"a":1,}"#, r#"{"a" 1}"#, "[1] x"] {
            assert!(json::parse(bad).is_err(), "{bad}");
        }
        let deep = alloc::format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(json::parse(&deep).is_err());
        let ok = alloc::format!("{}{}", "[".repeat(60), "]".repeat(60));
        assert!(json::parse(&ok).is_ok());
    }
}
