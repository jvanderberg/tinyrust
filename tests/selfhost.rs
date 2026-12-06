//! Tests for the compiler, std-lite, and utility extensions added to make
//! tinyrust self-hosting.

use tinyrust::borrowck;
use tinyrust::diag::{Diag, Level};
use tinyrust::sema::{self, Collect, Options};
use tinyrust::syntax::Edition;
use tinyrust::target;
use tinyrust::util::{Paged, I128, U128};

fn analyze_and_borrowck(src: &str) -> Vec<Diag> {
    let opts = Options {
        edition: Edition::E2021,
        overflow_checks: true,
        probe: None,
        all_std: false,
        lib: false,
    };
    let mut diags = Vec::new();
    let mut sink = Collect::default();
    let krate = sema::analyze("test.rs", src.as_bytes().to_vec(), opts, &mut diags, &mut sink);
    if let Some(krate) = krate {
        for body in sink.0.iter().filter(|b| krate.tcx.func(b.func).instance_of.is_none()) {
            diags.extend(borrowck::check_body(&krate.tcx, body).into_iter().filter(|d| d.level == Level::Error));
        }
    }
    diags
}

fn assert_ok(src: &str) {
    let diags = analyze_and_borrowck(src);
    assert!(
        diags.is_empty(),
        "unexpected diagnostics:\n{}",
        diags.iter().map(|d| format!("{}: {}", d.code.unwrap_or("-"), d.msg)).collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn u128_and_i128_helpers() {
    // U128 checked_mul_add and wrapping_add across the 64-bit limb boundary
    let mut x = U128::ZERO;
    for b in b"340282366920938463463374607431768211455" {
        x = x.checked_mul_add(10, (b - b'0') as u32).unwrap();
    }
    assert_eq!(x, U128::MAX);
    assert_eq!(x.checked_mul_add(10, 0), None);
    assert_eq!(U128::MAX.wrapping_add(U128::ONE), U128::ZERO);
    assert_eq!(U128::from_u64(u64::MAX).wrapping_add(U128::ONE), U128 { lo: 0, hi: 1 });
    assert!(U128 { lo: 0, hi: 1 } > U128::from_u64(u64::MAX));

    // I128 two's-complement arithmetic, shifts, bitops, ordering
    let neg1 = I128::from_i64(-1);
    assert!(neg1.is_neg());
    assert_eq!(neg1 + I128::ONE, I128::ZERO);
    assert_eq!(I128::ZERO - I128::ONE, neg1);
    assert_eq!(-I128::from_i64(42), I128::from_i64(-42));
    assert_eq!((-I128::from_i64(42)).unsigned_abs_u64(), 42);
    assert_eq!(I128::from_i64(i64::MIN).unsigned_abs_u64(), 1u64 << 63);
    assert!(I128::MIN < neg1 && neg1 < I128::ZERO && I128::ZERO < I128::MAX);

    let one_shl_64 = I128::ONE.shl_u32(64);
    assert_eq!(one_shl_64, I128::from_parts(0, 1));
    assert_eq!(one_shl_64.shr_u32(64), I128::ONE);
    assert_eq!(I128::from_i64(-8).shr_u32(2), I128::from_i64(-2));
    assert_eq!(I128::from_i64(-1).shr_u32(100), neg1);
    assert_eq!(I128::from_u64(0xf0).shl_u32(60), I128::from_parts(0, 0xf));
    assert_eq!((!I128::ZERO), neg1);
    assert_eq!((I128::from_u64(0xaa) | I128::from_u64(0x55)), I128::from_u64(0xff));
    assert_eq!((I128::from_u64(0xaa) & I128::from_u64(0x0f)), I128::from_u64(0x0a));
    assert_eq!((I128::from_u64(0xaa) ^ I128::from_u64(0xff)), I128::from_u64(0x55));
    assert_eq!(I128::from_f64(-123.0), I128::from_i64(-123));
    assert_eq!(I128::from_f64(123.0), I128::from_u64(123));
    assert_eq!(I128::from_i64(-123).as_f64(), -123.0);
}

#[test]
fn paged_custom_page_size() {
    let mut p = Paged::with_page(7);
    for i in 0..30u32 {
        p.push(i * 3);
    }
    assert_eq!(p.len(), 30);
    assert_eq!(p[0], 0);
    assert_eq!(p[7], 21);
    assert_eq!(p[29], 87);
    assert_eq!(p.get(30), None);
    p[14] = 999;
    assert_eq!(p.get(14), Some(&999));
    assert_eq!(p.iter().count(), 30);
}

#[test]
fn alloc_crate_and_macros() {
    assert_ok(
        r#"
        extern crate alloc;
        use alloc::vec::Vec;
        use alloc::string::String;

        fn main() {
            let v: Vec<i32> = alloc::vec![1, 2, 3];
            let s: String = alloc::format!("len={}", v.len());
            assert_eq!(s.as_str(), "len=3");
        }
        "#,
    );
}

#[test]
fn glob_import_explicit_shadowing() {
    assert_ok(
        r#"
        mod a {
            pub fn f() -> i32 { 1 }
            pub fn g() -> i32 { 2 }
        }
        mod b {
            pub fn f() -> i32 { 10 }
        }
        mod c {
            use super::a::*;
            use super::b::f;
            pub fn run() -> i32 { f() + g() }
        }
        fn main() {
            let _ = c::run();
        }
        "#,
    );
}

#[test]
fn tuple_destructuring_assignment_and_generic_assoc_const() {
    assert_ok(
        r#"
        struct List<T> { _p: core::marker::PhantomData<T> }
        impl<T> List<T> {
            const EMPTY: usize = 0;
        }
        fn main() {
            let mut a = 1i32;
            let mut b = 2i32;
            (a, b) = (b, a);
            let _ = (a, b, List::<u32>::EMPTY, List::<bool>::EMPTY);
        }
        "#,
    );
}

#[test]
fn derive_hash_slice_dispatch() {
    assert_ok(
        r#"
        use std::collections::HashMap;
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        struct Key(u32, u8);

        fn main() {
            let mut m: HashMap<Vec<Key>, i32> = HashMap::new();
            m.insert(vec![Key(1, 2), Key(3, 4)], 42);
            let _ = m.get(&vec![Key(1, 2), Key(3, 4)]);
        }
        "#,
    );
}

#[test]
fn cfg_on_match_arms_and_tail_exprs() {
    let _g = target::push_cfgs(&["custom_flag", "mode=\"fast\""]);
    assert_ok(
        r#"
        fn pick(x: u32) -> u32 {
            match x {
                #[cfg(custom_flag)]
                0 => 10,
                #[cfg(not(custom_flag))]
                0 => "wrong type if not stripped",
                #[cfg(mode = "fast")]
                1 => 20,
                _ => 30,
            }
        }
        fn tail() -> u32 {
            #[cfg(not(custom_flag))]
            {
                "also stripped"
            }
            #[cfg(custom_flag)]
            {
                42
            }
        }
        fn main() {
            let _ = pick(0) + tail();
        }
        "#,
    );
}

#[test]
fn new_std_lite_apis() {
    assert_ok(
        r#"
        use std::num::NonZeroU32;
        use std::sync::atomic::{AtomicPtr, Ordering};

        fn deref_ref<D: std::ops::Deref<Target = i32>>(d: D) -> i32 {
            *d
        }

        fn main() {
            let nz = NonZeroU32::new(7).unwrap();
            let _ = nz.get();
            let _ = true.then(|| 1i32);
            let _ = false.then_some(2i32);
            let _ = f32::from_bits(1.5f32.to_bits());
            let _ = f64::from_bits(2.5f64.to_bits());

            let mut x = 5i32;
            let ap = AtomicPtr::new(&mut x as *mut i32);
            let _ = ap.load(Ordering::Relaxed);
            let _ = deref_ref(&x);

            let o: Option<i32> = None;
            let _ = o.is_none_or(|v| v > 0);
            let _ = o.or_else(|| Some(3));
            let r: Option<Result<i32, &str>> = Some(Ok(4));
            let _ = r.transpose();

            let mut v: Vec<i32> = std::iter::repeat_n(1i32, 3).collect();
            v.resize_with(5, || 9);
            v.extend_from_within(1..3);
            let _: Result<(), ()> = v.iter().try_for_each(|_| Ok(()));

            let leaked: &'static mut i32 = Box::leak(Box::new(11));
            *leaked = 12;

            let s = "hello";
            let _ = s.get(1..4);

            let src = [1u8, 2, 3];
            let mut dst = [0u8; 3];
            unsafe {
                std::ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr(), 3);
            }
        }
        "#,
    );
}
