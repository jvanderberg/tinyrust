//@ milestone: M6
//@ expect: E0502
// Regression test: reborrows through more than 8 derefs must spill past the
// inline deref buffer in `borrowck::regions` rather than dropping constraints.
fn main() {
    let mut x = 1i32;
    let mut r0 = &mut x;
    let mut r1 = &mut r0;
    let mut r2 = &mut r1;
    let mut r3 = &mut r2;
    let mut r4 = &mut r3;
    let mut r5 = &mut r4;
    let mut r6 = &mut r5;
    let mut r7 = &mut r6;
    let mut r8 = &mut r7;
    let r9 = &mut r8;
    let p = &mut **********r9;
    let _q = &**********r9;
    *p = 2;
}
