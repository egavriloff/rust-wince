use core::ffi::{c_int, c_void};

unsafe extern "C" {
    fn memcmp(lhs: *const c_void, rhs: *const c_void, len: usize) -> c_int;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bcmp(lhs: *const c_void, rhs: *const c_void, len: usize) -> c_int {
    unsafe { memcmp(lhs, rhs, len) }
}
