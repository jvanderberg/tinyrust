//@ milestone: M6
//@ expect: E0506
// Regression test: closures nested more than 16 deep must still propagate
// their captured borrow regions through borrowck (`places::nregions_in`).
fn main() {
    let mut x = 7i32;
    let r = &x;
    let c0 = move || *r;
    let c1 = move || c0();
    let c2 = move || c1();
    let c3 = move || c2();
    let c4 = move || c3();
    let c5 = move || c4();
    let c6 = move || c5();
    let c7 = move || c6();
    let c8 = move || c7();
    let c9 = move || c8();
    let c10 = move || c9();
    let c11 = move || c10();
    let c12 = move || c11();
    let c13 = move || c12();
    let c14 = move || c13();
    let c15 = move || c14();
    let c16 = move || c15();
    let c17 = move || c16();
    let c18 = move || c17();
    x = 8;
    let _y = c18();
}
