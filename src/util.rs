//! Small shared helpers, kept out of line and monomorphic for the
//! board's text.

use alloc::vec::Vec;

/// Sort in place: a heapsort, a few hundred bytes of text where each
/// `sort_unstable` instantiation is 2-5 KiB (the board's text is scarce).
/// Not stable; pack a compound key into the u64 (`a << 32 | b` sorts as
/// `(a, b)`).
pub fn sort_u64(v: &mut [u64]) {
    fn down(v: &mut [u64], mut i: usize, n: usize) {
        let x = v[i];
        loop {
            let mut c = 2 * i + 1;
            if c >= n {
                break;
            }
            if c + 1 < n && v[c + 1] > v[c] {
                c += 1;
            }
            if x >= v[c] {
                break;
            }
            v[i] = v[c];
            i = c;
        }
        v[i] = x;
    }
    let n = v.len();
    for i in (0..n / 2).rev() {
        down(v, i, n);
    }
    for end in (1..n).rev() {
        v.swap(0, end);
        down(v, 0, end);
    }
}

/// A map from u32 ids (`Sym`, `FnId`, `TyId`: never `u32::MAX`) to u32
/// values: open addressing, linear probing, grown at 3/4 load. For tables
/// whose keys are a few of a large id space (the crate's ids come after
/// std's): a dense Vec indexed by the id spans all of std's ids at the
/// first use. One monomorphic type, for the board's text.
#[derive(Default, Clone)]
pub struct IdMap {
    t: Vec<(u32, u32)>,
    n: usize,
}

const EMPTY: u32 = u32::MAX;

impl IdMap {
    /// The slot holding `key`, or the empty one where it goes (`t` not empty).
    #[inline]
    fn slot(&self, key: u32) -> usize {
        let m = self.t.len() - 1;
        let mut i = (key.wrapping_mul(0x9e37_79b1) >> (32 - self.t.len().trailing_zeros())) as usize;
        loop {
            let k = self.t[i].0;
            if k == key || k == EMPTY {
                return i;
            }
            i = (i + 1) & m;
        }
    }

    #[inline(never)]
    pub fn get(&self, key: u32) -> Option<u32> {
        if self.t.is_empty() {
            return None;
        }
        let s = self.t[self.slot(key)];
        if s.0 == key { Some(s.1) } else { None }
    }

    #[inline(never)]
    pub fn insert(&mut self, key: u32, val: u32) {
        debug_assert!(key != EMPTY);
        if (self.n + 1) * 4 > self.t.len() * 3 {
            let old = core::mem::take(&mut self.t);
            self.t = alloc::vec![(EMPTY, 0); (old.len() * 2).max(16)];
            for (k, v) in old {
                if k != EMPTY {
                    let i = self.slot(k);
                    self.t[i] = (k, v);
                }
            }
        }
        let i = self.slot(key);
        if self.t[i].0 == EMPTY {
            self.n += 1;
        }
        self.t[i] = (key, val);
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// The (key, value) pairs, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.t.iter().copied().filter(|x| x.0 != EMPTY)
    }
}

/// A Vec in pages of `page` (each its own allocation): growing never copies
/// and leaves no hole, and the slack is under one page. A big Vec that
/// doubles copies itself (no mremap on the board) and its old block is a
/// hole below the new one, which the ATRANS block's size counts (G198:
/// std_btree needed 2.5 MiB of block for 1.5 MiB of heap).
#[derive(Clone, Debug)]
pub struct Paged<T> {
    pages: Vec<Vec<T>>,
    n: usize,
    page: usize,
}

impl<T> Default for Paged<T> {
    fn default() -> Self {
        Paged { pages: Vec::new(), n: 0, page: 64 }
    }
}

impl<T> Paged<T> {
    pub fn with_page(page: usize) -> Self {
        assert!(page > 0, "Paged page size must be > 0");
        Paged { pages: Vec::new(), n: 0, page }
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    pub fn push(&mut self, x: T) {
        if self.n % self.page == 0 {
            self.pages.push(Vec::with_capacity(self.page));
        }
        let p = self.n / self.page;
        self.pages[p].push(x);
        self.n += 1;
    }
    pub fn get(&self, i: usize) -> Option<&T> {
        self.pages.get(i / self.page).and_then(|p| p.get(i % self.page))
    }
    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        self.pages.get_mut(i / self.page).and_then(|p| p.get_mut(i % self.page))
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.pages.iter().flatten()
    }
}

impl<T> core::ops::Index<usize> for Paged<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self.pages[i / self.page][i % self.page]
    }
}

impl<T> core::ops::IndexMut<usize> for Paged<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.pages[i / self.page][i % self.page]
    }
}

/// Fixed 64-entry-per-page [`Paged`] variant using bit-shifts (`i >> 6`,
/// `i & 63`) instead of runtime integer division on the hot `Tcx::kind` path.
#[derive(Clone, Debug)]
pub struct Paged64<T> {
    pages: Vec<Vec<T>>,
    n: usize,
}

impl<T> Default for Paged64<T> {
    fn default() -> Self {
        Paged64 { pages: Vec::new(), n: 0 }
    }
}

impl<T> Paged64<T> {
    #[inline]
    pub fn len(&self) -> usize {
        self.n
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    pub fn push(&mut self, x: T) {
        if self.n & 63 == 0 {
            self.pages.push(Vec::with_capacity(64));
        }
        let p = self.n >> 6;
        self.pages[p].push(x);
        self.n += 1;
    }
    #[inline]
    pub fn get(&self, i: usize) -> Option<&T> {
        self.pages.get(i >> 6).and_then(|p| p.get(i & 63))
    }
    #[inline]
    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        self.pages.get_mut(i >> 6).and_then(|p| p.get_mut(i & 63))
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.pages.iter().flatten()
    }
}

impl<T> core::ops::Index<usize> for Paged64<T> {
    type Output = T;
    #[inline]
    fn index(&self, i: usize) -> &T {
        &self.pages[i >> 6][i & 63]
    }
}

impl<T> core::ops::IndexMut<usize> for Paged64<T> {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.pages[i >> 6][i & 63]
    }
}

/// Values for ids `0..n`, each made on first use and kept: a library's
/// fns and FnInfos (std has ~2,700; a compile decodes a few dozen to a few
/// hundred). Sparse: an [`IdMap`] from the id to its box, not a slot per
/// id (C5: 4 B a fn, ~11 KB a table, for fns never used).
pub struct LazySlots<T> {
    n: u32,
    at: core::cell::RefCell<IdMap>,
    items: core::cell::RefCell<Vec<alloc::boxed::Box<T>>>,
}

impl<T> Default for LazySlots<T> {
    fn default() -> Self {
        LazySlots::new(0)
    }
}

impl<T: Clone> Clone for LazySlots<T> {
    fn clone(&self) -> Self {
        LazySlots { n: self.n, at: core::cell::RefCell::new(self.at.borrow().clone()), items: core::cell::RefCell::new(self.items.borrow().clone()) }
    }
}

impl<T> LazySlots<T> {
    pub fn new(n: u32) -> Self {
        LazySlots { n, at: Default::default(), items: Default::default() }
    }
    pub fn len(&self) -> usize {
        self.n as usize
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    /// The value for `i` (< len), made by `f` the first time.
    pub fn get_or_init(&self, i: u32, f: impl FnOnce() -> T) -> &T {
        if let Some(k) = self.at.borrow().get(i) {
            return self.item(k);
        }
        // (no borrow held while `f` runs: it may ask for others)
        let v = alloc::boxed::Box::new(f());
        if let Some(k) = self.at.borrow().get(i) {
            return self.item(k);
        }
        let k = {
            let mut items = self.items.borrow_mut();
            items.push(v);
            items.len() as u32 - 1
        };
        self.at.borrow_mut().insert(i, k);
        self.item(k)
    }
    fn item(&self, k: u32) -> &T {
        let p: *const T = &*self.items.borrow()[k as usize];
        // SAFETY: a box is only ever pushed, never removed or replaced
        // while `self` is shared (only `get_mut`, under `&mut self`, reaches
        // one mutably), and its value doesn't move when `items` grows. So
        // the value lives, unchanged, as long as this borrow of `self`.
        unsafe { &*p }
    }
    /// The value for `i`, if it was made.
    pub fn get_mut(&mut self, i: u32) -> Option<&mut T> {
        let k = self.at.get_mut().get(i)?;
        Some(&mut *self.items.get_mut()[k as usize])
    }
}

/// Unsigned 128-bit integer built from two `u64`s (tinyrust itself has no
/// built-in `u128`/`i128` types).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct U128 {
    pub lo: u64,
    pub hi: u64,
}

impl U128 {
    pub const ZERO: U128 = U128 { lo: 0, hi: 0 };
    pub const ONE: U128 = U128 { lo: 1, hi: 0 };
    pub const MAX: U128 = U128 { lo: u64::MAX, hi: u64::MAX };

    pub const fn from_u64(lo: u64) -> U128 {
        U128 { lo, hi: 0 }
    }

    pub const fn as_i128(self) -> I128 {
        I128 { lo: self.lo, hi: self.hi as i64 }
    }

    pub fn as_f64(self) -> f64 {
        (self.hi as f64) * 18446744073709551616.0 + (self.lo as f64)
    }

    pub fn wrapping_add(self, rhs: U128) -> U128 {
        let (lo, carry) = self.lo.overflowing_add(rhs.lo);
        U128 { lo, hi: self.hi.wrapping_add(rhs.hi).wrapping_add(carry as u64) }
    }

    /// `self * base + d` for `base <= 16` and `d < base`, returning `None` on overflow.
    pub fn checked_mul_add(self, base: u32, d: u32) -> Option<U128> {
        let b = base as u64;
        let c0 = (self.lo & 0xffff_ffff) * b + d as u64;
        let c1 = (self.lo >> 32) * b + (c0 >> 32);
        let c2 = (self.hi & 0xffff_ffff) * b + (c1 >> 32);
        let c3 = (self.hi >> 32) * b + (c2 >> 32);
        if (c3 >> 32) != 0 {
            return None;
        }
        Some(U128 {
            lo: (c0 & 0xffff_ffff) | (c1 << 32),
            hi: (c2 & 0xffff_ffff) | (c3 << 32),
        })
    }
}

impl core::cmp::Ord for U128 {
    fn cmp(&self, other: &U128) -> core::cmp::Ordering {
        self.hi.cmp(&other.hi).then_with(|| self.lo.cmp(&other.lo))
    }
}

impl core::cmp::PartialOrd for U128 {
    fn partial_cmp(&self, other: &U128) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Signed two's-complement 128-bit integer built from `(u64, i64)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct I128 {
    pub lo: u64,
    pub hi: i64,
}

impl I128 {
    pub const ZERO: I128 = I128 { lo: 0, hi: 0 };
    pub const ONE: I128 = I128 { lo: 1, hi: 0 };
    pub const MAX: I128 = I128 { lo: u64::MAX, hi: i64::MAX };
    pub const MIN: I128 = I128 { lo: 0, hi: i64::MIN };

    pub const fn from_i64(v: i64) -> I128 {
        I128 { lo: v as u64, hi: v >> 63 }
    }

    pub const fn from_u64(v: u64) -> I128 {
        I128 { lo: v, hi: 0 }
    }

    pub const fn from_parts(lo: u64, hi: i64) -> I128 {
        I128 { lo, hi }
    }

    pub const fn as_u128(self) -> U128 {
        U128 { lo: self.lo, hi: self.hi as u64 }
    }

    pub const fn as_u64(self) -> u64 {
        self.lo
    }

    pub const fn as_i64(self) -> i64 {
        self.lo as i64
    }

    pub const fn as_u32(self) -> u32 {
        self.lo as u32
    }

    pub const fn is_neg(self) -> bool {
        self.hi < 0
    }

    pub fn unsigned_abs_u64(self) -> u64 {
        debug_assert!(self.hi == 0 || self.hi == -1);
        if self.hi < 0 {
            self.lo.wrapping_neg()
        } else {
            self.lo
        }
    }

    pub fn as_f64(self) -> f64 {
        if self.hi < 0 {
            -((-self).as_u128().as_f64())
        } else {
            self.as_u128().as_f64()
        }
    }

    /// Conversion from a finite `f64` already clamped to `i64::MIN..=u64::MAX`.
    pub fn from_f64(f: f64) -> I128 {
        if f < 0.0 {
            I128::from_i64(f as i64)
        } else {
            I128::from_u64(f as u64)
        }
    }

    pub const fn shl_u32(self, s: u32) -> I128 {
        if s == 0 {
            self
        } else if s < 64 {
            I128 { lo: self.lo << s, hi: (((self.hi as u64) << s) | (self.lo >> (64 - s))) as i64 }
        } else if s < 128 {
            I128 { lo: 0, hi: (self.lo << (s - 64)) as i64 }
        } else {
            I128::ZERO
        }
    }

    pub const fn shr_u32(self, s: u32) -> I128 {
        if s == 0 {
            self
        } else if s < 64 {
            I128 { lo: (self.lo >> s) | ((self.hi as u64) << (64 - s)), hi: self.hi >> s }
        } else if s < 128 {
            I128 { lo: (self.hi >> (s - 64)) as u64, hi: self.hi >> 63 }
        } else {
            I128 { lo: (self.hi >> 63) as u64, hi: self.hi >> 63 }
        }
    }
}

impl core::cmp::Ord for I128 {
    fn cmp(&self, other: &I128) -> core::cmp::Ordering {
        self.hi.cmp(&other.hi).then_with(|| self.lo.cmp(&other.lo))
    }
}

impl core::cmp::PartialOrd for I128 {
    fn partial_cmp(&self, other: &I128) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl core::ops::Add for I128 {
    type Output = I128;
    fn add(self, rhs: I128) -> I128 {
        let (lo, carry) = self.lo.overflowing_add(rhs.lo);
        I128 { lo, hi: self.hi.wrapping_add(rhs.hi).wrapping_add(carry as i64) }
    }
}

impl core::ops::Sub for I128 {
    type Output = I128;
    fn sub(self, rhs: I128) -> I128 {
        let (lo, borrow) = self.lo.overflowing_sub(rhs.lo);
        I128 { lo, hi: self.hi.wrapping_sub(rhs.hi).wrapping_sub(borrow as i64) }
    }
}

impl core::ops::Neg for I128 {
    type Output = I128;
    fn neg(self) -> I128 {
        I128::ZERO - self
    }
}

impl core::ops::Not for I128 {
    type Output = I128;
    fn not(self) -> I128 {
        I128 { lo: !self.lo, hi: !self.hi }
    }
}

impl core::ops::BitAnd for I128 {
    type Output = I128;
    fn bitand(self, rhs: I128) -> I128 {
        I128 { lo: self.lo & rhs.lo, hi: self.hi & rhs.hi }
    }
}

impl core::ops::BitOr for I128 {
    type Output = I128;
    fn bitor(self, rhs: I128) -> I128 {
        I128 { lo: self.lo | rhs.lo, hi: self.hi | rhs.hi }
    }
}

impl core::ops::BitXor for I128 {
    type Output = I128;
    fn bitxor(self, rhs: I128) -> I128 {
        I128 { lo: self.lo ^ rhs.lo, hi: self.hi ^ rhs.hi }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn heapsort() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for n in [0usize, 1, 2, 3, 7, 64, 1000] {
            let mut v: Vec<u64> = (0..n)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    x % 50
                })
                .collect();
            let mut w = v.clone();
            w.sort_unstable();
            sort_u64(&mut v);
            assert_eq!(v, w);
        }
    }

    #[test]
    fn lazy_slots() {
        let s: LazySlots<alloc::string::String> = LazySlots::new(100);
        let a = s.get_or_init(7, || "seven".into());
        let mut made = 0;
        for i in 0..100u32 {
            s.get_or_init(i, || {
                made += 1;
                alloc::format!("{i}")
            });
        }
        assert_eq!((a.as_str(), made), ("seven", 99));
        // a value made while another is being made
        let t: LazySlots<u32> = LazySlots::new(4);
        assert_eq!(*t.get_or_init(0, || *t.get_or_init(1, || 5) + 1), 6);
        let mut c = s.clone();
        c.get_mut(3).unwrap().push('!');
        assert_eq!((c.get_or_init(3, || unreachable!()).as_str(), s.get_or_init(3, || unreachable!()).as_str()), ("3!", "3"));
        assert!(LazySlots::<u8>::new(2).get_mut(0).is_none());
    }

    #[test]
    fn idmap() {
        let mut m = IdMap::default();
        assert_eq!(m.get(3), None);
        for k in 0..5000u32 {
            m.insert(k * 7 + 1, k);
        }
        m.insert(8, 99);
        assert_eq!(m.len(), 5000);
        for k in 0..5000u32 {
            assert_eq!(m.get(k * 7 + 1), Some(if k == 1 { 99 } else { k }));
            assert_eq!(m.get(k * 7 + 2), None);
        }
        assert_eq!(m.iter().count(), 5000);
    }
}
