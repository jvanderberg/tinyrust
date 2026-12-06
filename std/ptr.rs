//! `std::ptr`: `null`, `null_mut`, and the raw pointers' methods
//! (`PtrExt`, in the prelude: tinyrust's raw pointers have none of their own).

use super::intrinsics::{ptr_add, ptr_read, ptr_write, size_of};
use super::slice::addr;

/// A zero address, read as a pointer. G46: tinyrust rejects `0 as *const T`
/// (E0606), which rustc accepts:
/// `fn main() { let c = 0 as *const u8; }`
pub fn null<T>() -> *const T {
    let z: usize = 0;
    unsafe { ptr_read(&z as *const usize as *const *const T) }
}

pub fn null_mut<T>() -> *mut T {
    let z: usize = 0;
    unsafe { ptr_read(&z as *const usize as *const *mut T) }
}

pub unsafe fn copy_nonoverlapping<T>(src: *const T, dst: *mut T, count: usize) {
    if size_of::<T>() == 0 {
        return;
    }
    let mut i = 0;
    while i < count {
        unsafe {
            ptr_write(ptr_add(dst, i), ptr_read(ptr_add(src as *mut T, i) as *const T));
        }
        i += 1;
    }
}

/// core's inherent pointer methods. `add`, `offset` and `sub` count in
/// elements (wrapping, as the machine's add does; core's are UB past the
/// allocation).
pub trait PtrExt: Sized {
    fn is_null(self) -> bool;
    unsafe fn add(self, count: usize) -> Self;
    unsafe fn offset(self, count: isize) -> Self;
    unsafe fn sub(self, count: usize) -> Self;
}

impl<T> PtrExt for *const T {
    fn is_null(self) -> bool {
        addr(self as *mut T) == 0
    }
    unsafe fn add(self, count: usize) -> *const T {
        unsafe { ptr_add(self as *mut T, count) as *const T }
    }
    unsafe fn offset(self, count: isize) -> *const T {
        unsafe { ptr_add(self as *mut T, count as usize) as *const T }
    }
    unsafe fn sub(self, count: usize) -> *const T {
        // -count, wrapping: !count + 1
        unsafe { ptr_add(ptr_add(self as *mut T, !count), 1) as *const T }
    }
}

impl<T> PtrExt for *mut T {
    fn is_null(self) -> bool {
        addr(self) == 0
    }
    unsafe fn add(self, count: usize) -> *mut T {
        unsafe { ptr_add(self, count) }
    }
    unsafe fn offset(self, count: isize) -> *mut T {
        unsafe { ptr_add(self, count as usize) }
    }
    unsafe fn sub(self, count: usize) -> *mut T {
        unsafe { ptr_add(ptr_add(self, !count), 1) }
    }
}
