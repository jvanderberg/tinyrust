//! std as a library (docs/m5-rmeta.md): `std.rmeta`, read through a
//! [`Pread`] (the open file on the board: only the trailer, the sections
//! while they are imported, and each body blob when mono needs it are in
//! memory), its tables imported into the user crate's `Tcx` and
//! interner, and its generic bodies fetched by the reader's fn ids.
//! Workstream F; sema's side (the sema section, `Sema::import_std`) is H's.
//!
//! The import appends std's files, ADTs and data after what the crate has
//! (so each is a contiguous range: `Remap::fns[i] == fns[0] + i`), and
//! re-interns its types (not contiguous: through `Remap::ty`). Symbols are
//! interned. std's fns are ids `0..nfns`, each decoded from its record on
//! first use (`ty::Fns`, through [`StdFns`]): a compile uses a few dozen of
//! std's hundreds. Non-generic Rust fns come in as `Foreign` (their code is
//! in libstd.a), generic ones as `Local` (instantiated from their blobs),
//! the runtime's as the `Extern`s std declared, under their own symbols.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use super::rmeta::{data_at, decode_fn, group_prefix, FnSum, Owned, Pread, Rmeta, StrIndex, DATA_GROUP, STD, STR_GROUP};
use super::{decode_body, decode_body_into_scratch, BodyScratch, Error, Remap, R};
use crate::ir::Body;
use crate::syntax::intern::Interner;
use crate::ty::{DataDef, FnDef, FnId, FnKind, Tcx, TyId};

type Reader = Rc<RefCell<Rmeta<Box<dyn Pread>>>>;

pub struct StdLib {
    rm: Reader,
    /// std's ids (the writer's) to the crate's, once imported
    pub remap: Rc<Remap>,
}

/// Reads bytes of std.rmeta's sema section by offset.
#[derive(Clone)]
pub struct SemaRecords(Reader);

impl SemaRecords {
    pub fn read_into(&self, off: u32, len: u32, buf: &mut Vec<u8>) -> R<()> {
        self.0.borrow_mut().read_in_into(super::Sec::Sema, off, len, buf)
    }
    /// The section's length.
    pub fn len(&self) -> u32 {
        self.0.borrow_mut().sec_len(super::Sec::Sema)
    }
}

impl super::leb::Fill for SemaRecords {
    fn fill_into(&self, off: u32, len: u32, buf: &mut Vec<u8>) -> R<()> {
        self.0.borrow_mut().read_in_into(super::Sec::Sema, off, len, buf)
    }
}

/// std's files' line tables, read one at a time when a location is asked.
struct StdLines(Reader, core::cell::RefCell<Vec<u8>>);

impl crate::ty::LazyLines for StdLines {
    fn line_of(&self, off: u32, len: u32, at: u32) -> (u32, u32) {
        let mut b = self.1.borrow_mut();
        if self.0.borrow_mut().read_in_into(super::Sec::Files, off, len, &mut b).is_err() {
            b.clear();
        }
        let mut r = super::leb::Rd::new(&b);
        let (mut line, mut start) = (0, 0u32);
        for i in 0..r.count().unwrap_or(0) as u32 {
            let s = start.wrapping_add(r.u32().unwrap_or(0));
            if s > at {
                break;
            }
            (line, start) = (i, s);
        }
        if b.capacity() > 4096 {
            *b = Vec::new();
        }
        (line, start)
    }
}

/// Group `g` of the strings section's strings or prefixes (`at`: the
/// offset of each group's first, then the end), into `c` unless it holds
/// it (`c.0`: the group + 1).
fn group(rm: &Reader, at: &[u32], g: usize, c: &mut (usize, Vec<u8>)) {
    if c.0 != g + 1 {
        let (a, b) = (at.get(g).copied().unwrap_or(0), at.get(g + 1).copied().unwrap_or(0));
        c.0 = g + 1;
        if rm.borrow_mut().read_in_into(super::Sec::Strings, a, b.saturating_sub(a), &mut c.1).is_err() {
            c.1.clear();
        }
    }
}

/// std's strings for the interner (item 8): the group of
/// [`STR_GROUP`] holding one read when it is used, and kept until another
/// is; found by hash through the str_index section (G262).
struct StdStrs(Reader, StrIndex, RefCell<(usize, Vec<u8>)>, RefCell<Vec<u8>>);

impl StdStrs {
    fn eq_at(&self, k: u32, s: &[u8]) -> bool {
        let mut c = self.2.borrow_mut();
        group(&self.0, &self.1.strs, k as usize / STR_GROUP, &mut c);
        let mut r = super::leb::Rd::new(&c.1);
        for _ in 0..k as usize % STR_GROUP {
            let _ = r.bytes();
        }
        r.bytes().ok() == Some(s)
    }
}

impl crate::syntax::intern::LazyStrs for StdStrs {
    fn read(&self, k: u32) -> Vec<u8> {
        let mut c = self.2.borrow_mut();
        group(&self.0, &self.1.strs, k as usize / STR_GROUP, &mut c);
        let mut r = super::leb::Rd::new(&c.1);
        for _ in 0..k as usize % STR_GROUP {
            let _ = r.bytes();
        }
        r.bytes().map(<[u8]>::to_vec).unwrap_or_default()
    }
    fn find(&self, s: &[u8], h: u32) -> Option<u32> {
        let (b, t) = (&self.1.buckets, (h >> 24) as usize);
        let (lo, hi) = (b[t], b[t + 1]);
        if hi <= lo {
            return None;
        }
        let mut w = core::mem::take(&mut *self.3.borrow_mut());
        let ok = self.0.borrow_mut().read_in_into(super::Sec::StrIndex, self.1.by_hash + 4 * lo, 4 * (hi - lo), &mut w).is_ok();
        let res = if ok {
            w.chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .filter(|x| x >> 16 == h & 0xffff)
                .map(|x| x & 0xffff)
                .find(|&k| k < self.1.n && self.eq_at(k, s))
        } else {
            None
        };
        if w.capacity() <= 4096 {
            *self.3.borrow_mut() = w;
        }
        res
    }
}

/// std's fn symbol prefixes (G262): a group read when one is used.
struct StdPrefixes(Reader, Vec<u32>, RefCell<(usize, Vec<u8>)>);

impl super::LazyPrefixes for StdPrefixes {
    fn prefix(&self, k: u32) -> Option<alloc::string::String> {
        let i = (k as usize).checked_sub(1)?;
        if i / STR_GROUP + 1 >= self.1.len() {
            return None;
        }
        let mut c = self.2.borrow_mut();
        group(&self.0, &self.1, i / STR_GROUP, &mut c);
        group_prefix(&c.1, i % STR_GROUP).ok()
    }
}

/// std's data for `ty::Datas`: an item's group read and decoded up to it.
struct StdData {
    rm: Reader,
    m: Rc<Remap>,
    /// `FnSum::data`
    at: Vec<u32>,
    failed: Cell<bool>,
    buf: RefCell<Vec<u8>>,
}

impl crate::ty::LazyData for StdData {
    fn load(&self, i: u32) -> DataDef {
        let (g, k) = (i as usize / DATA_GROUP, i as usize % DATA_GROUP);
        let (a, b) = (self.at[g], self.at[g + 1]);
        let mut buf = core::mem::take(&mut *self.buf.borrow_mut());
        let r = self.rm.borrow_mut().read_in_into(super::Sec::Data, a, b - a, &mut buf);
        let out = r.and_then(|()| data_at(&buf, k, &self.m)).unwrap_or_else(|_| {
            // reported by the driver (`Datas::load_failed`)
            self.failed.set(true);
            DataDef::Bytes(Vec::new())
        });
        if buf.capacity() <= 4096 {
            *self.buf.borrow_mut() = buf;
        }
        out
    }
    fn failed(&self) -> bool {
        self.failed.get()
    }
}

/// std's fns for `ty::Fns`: one record read and decoded per fn used.
pub struct StdFns {
    rm: Reader,
    m: Rc<Remap>,
    sum: FnSum,
    failed: Cell<bool>,
    buf: RefCell<Vec<u8>>,
}

impl crate::ty::LazyFns for StdFns {
    fn load(&self, i: u32) -> FnDef {
        let mut rec = core::mem::take(&mut *self.buf.borrow_mut());
        let r = self.rm.borrow_mut().fn_record_into(i, &mut rec);
        let out = match r.and_then(|()| decode_fn(&rec, &self.m)) {
            Ok(f) => f,
            Err(_) => {
                // reported by the driver (`Fns::load_failed`)
                self.failed.set(true);
                let (name, file) = (crate::syntax::intern::Sym::from_index(0), crate::diag::FileId(0));
                FnDef { name, symbol: Default::default(), kind: FnKind::Foreign, params: Vec::new(), ret: TyId(0), diverges: false, regions: None, span: Default::default(), file, generics: 0, copy_params: 0, instance_of: None }
            }
        };
        if rec.capacity() <= 4096 {
            *self.buf.borrow_mut() = rec;
        }
        out
    }
    fn failed(&self) -> bool {
        self.failed.get()
    }
    fn by_hash(&self, h: u32) -> Vec<u32> {
        let k = (h >> 24) as usize;
        let (a, b) = (self.sum.buckets[k], self.sum.buckets[k + 1]);
        let mut buf = core::mem::take(&mut *self.buf.borrow_mut());
        let ok = self.rm.borrow_mut().read_in_into(super::Sec::Lang, self.sum.by_hash + a * 8, (b - a) * 8, &mut buf).is_ok();
        let w = |p: &[u8], i: usize| u32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
        let out = if ok {
            buf.chunks_exact(8).filter(|p| w(p, 0) == h).map(|p| w(p, 4)).collect()
        } else {
            Vec::new()
        };
        if buf.capacity() <= 4096 {
            *self.buf.borrow_mut() = buf;
        }
        out
    }
    fn generic(&self, i: u32) -> bool {
        self.sum.generic[i as usize / 32] >> (i % 32) & 1 != 0
    }
}

impl StdLib {
    /// Open `std.rmeta`'s bytes: an `.rmeta` of this format
    /// ([`Error::Format`]), marked std and written by this tinyrust build
    /// ([`Error::Stale`]).
    pub fn open(bytes: Vec<u8>) -> R<StdLib> {
        StdLib::open_reader(Box::new(Owned(bytes)))
    }

    /// Open `std.rmeta` through a reader (the file itself), as [`open`](StdLib::open).
    pub fn open_reader(p: Box<dyn Pread>) -> R<StdLib> {
        let rm = Rmeta::open(p)?;
        if rm.flags() & STD == 0 || rm.build() != super::BUILD_ID {
            return Err(Error::Stale);
        }
        Ok(StdLib { rm: Rc::new(RefCell::new(rm)), remap: Rc::default() })
    }

    /// Host only: the import records the types read (`Remap::touched`).
    #[cfg(not(feature = "small"))]
    pub fn record(&mut self) {
        self.rm.borrow_mut().record = true;
    }

    /// Import std's tables into `tcx` and `sy` (once, before the crate's
    /// own items).
    /// std's fns are decoded on demand when they are the first (as sema
    /// imports std); after fns the crate has already, all at once (host
    /// only: tests; on the board, an error).
    pub fn import(&mut self, tcx: &mut Tcx, sy: &mut Interner) -> R<()> {
        #[cfg(not(feature = "small"))]
        if !tcx.fns.is_empty() {
            self.remap = Rc::new(self.rm.borrow_mut().import(tcx, sy)?);
            return Ok(());
        }
        // std's strings stay in the file (item 8), found through its
        // index (G262; before the import, which borrows the reader)
        let mut ix = self.rm.borrow_mut().str_index()?;
        let (n, pfx) = (ix.n, core::mem::take(&mut ix.prefixes));
        let lo = sy.len() as u32;
        let dups = sy.begin_lazy(Rc::new(Box::new(StdStrs(self.rm.clone(), ix, RefCell::default(), RefCell::default()))), n as usize).ok_or(Error::Corrupt)?;
        let pfx: Rc<Box<dyn super::LazyPrefixes>> = Rc::new(Box::new(StdPrefixes(self.rm.clone(), pfx, RefCell::default())));
        let lines: Rc<Box<dyn crate::ty::LazyLines>> = Rc::new(Box::new(StdLines(self.rm.clone(), core::cell::RefCell::new(Vec::new()))));
        let (m, mut sum) = self.rm.borrow_mut().import_lazy(tcx, sy, lines, (lo, n, dups), pfx)?;
        self.remap = Rc::new(m);
        let at = core::mem::take(&mut sum.data);
        tcx.data.set_lib(self.remap.data.n, Rc::new(Box::new(StdData { rm: self.rm.clone(), m: self.remap.clone(), at, failed: Cell::new(false), buf: RefCell::default() })));
        let n = self.remap.fns.n;
        tcx.fns.set_lib(n, Rc::new(Box::new(StdFns { rm: self.rm.clone(), m: self.remap.clone(), sum, failed: Cell::new(false), buf: RefCell::default() })));
        Ok(())
    }

    /// The sema section's records, read one at a time (sema's FnInfos,
    /// decoded on demand).
    pub fn sema_records(&self) -> SemaRecords {
        SemaRecords(self.rm.clone())
    }

    /// The sema section's bytes (H's encoding).
    pub fn sema(&mut self) -> R<Vec<u8>> {
        self.rm.borrow_mut().sema()
    }

    /// The crate's fn `f`, if it is one of std's: its id in std.
    pub fn std_fn(&self, f: FnId) -> Option<u32> {
        let r = self.remap.fns;
        let i = f.0.checked_sub(r.lo)?;
        (r.imported() && i < r.n).then_some(i)
    }

    /// The body of std's generic fn `f` (the crate's id), its ids the
    /// crate's: the IR borrowck left (drops elaborated), as the generic
    /// store would hold it. None: not std's, or std has no body for it.
    pub fn body(&mut self, f: FnId) -> R<Option<Body>> {
        let Some(i) = self.std_fn(f) else { return Ok(None) };
        let b = self.rm.borrow_mut().body_blob(i)?;
        match b {
            Some(b) => decode_body(&b, &self.remap).map(Some),
            None => Ok(None),
        }
    }

    /// Like [`body`], decoding directly into `sc` to reuse both the raw blob
    /// buffer and the `Body` / `Vec<Stmt>` allocations.
    pub fn body_into(&mut self, f: FnId, sc: &mut BodyScratch) -> R<bool> {
        let Some(i) = self.std_fn(f) else { return Ok(false) };
        if !self.rm.borrow_mut().body_blob_into(i, &mut sc.blob)? {
            return Ok(false);
        }
        let blob = core::mem::take(&mut sc.blob);
        let r = decode_body_into_scratch(&blob, &self.remap, sc);
        sc.blob = blob;
        r?;
        Ok(true)
    }
}
