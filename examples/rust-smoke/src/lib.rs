//! Version 1 of the DLL smoke test ABI. All scalars are 32-bit ARM PCS words.
#![cfg_attr(target_arch = "arm", no_std)]

#[cfg(all(target_arch = "arm", not(test)))]
extern crate wince_runtime;

use core::ffi::c_void;

/// CE DllMain. All notifications succeed without touching loader state.
#[unsafe(no_mangle)]
pub extern "system" fn dll_entry(_: *mut c_void, _: u32, _: *mut c_void) -> i32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn RustSmokeVersion() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn RustSmokeAdd(left: u32, right: u32) -> u32 {
    left.wrapping_add(right)
}

static MASKS: [u8; 4] = [1, 2, 4, 8];

/// XOR the first `len` bytes in place with the repeating masks 1, 2, 4, 8.
/// Return 0 on success, -1 for a null nonempty buffer, or -2 when
/// `len > capacity` or `len > 16`. Check lengths first. Rejected calls
/// leave memory untouched. A zero-length call accepts NULL.
///
/// # Safety
///
/// If non-null with accepted nonzero lengths, `buffer` must point to `len`
/// initialized, exclusively accessible writable bytes in one allocation.
/// The caller owns the buffer. The DLL borrows it only for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RustSmokeTransform(buffer: *mut u8, len: u32, capacity: u32) -> i32 {
    if len > capacity || len > 16 {
        return -2;
    }
    if len == 0 {
        return 0;
    }
    if buffer.is_null() {
        return -1;
    }

    // SAFETY: the caller supplies the initialized exclusive range documented above.
    let bytes = unsafe { core::slice::from_raw_parts_mut(buffer, len as usize) };
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte ^= MASKS[index & 3];
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::null_mut;

    #[test]
    fn version_and_wrapping_add() {
        assert_eq!(RustSmokeVersion(), 1);
        assert_eq!(RustSmokeAdd(17, 25), 42);
        assert_eq!(RustSmokeAdd(u32::MAX, 2), 1);
    }

    #[test]
    fn transform_preserves_bytes_outside_the_range() {
        let mut bytes = [0xaa, 0x00, 0x7f, 0x80, 0xff, 0xbb];
        // SAFETY: four initialized bytes are available after the first guard.
        assert_eq!(
            unsafe { RustSmokeTransform(bytes[1..].as_mut_ptr(), 4, 4) },
            0
        );
        assert_eq!(bytes, [0xaa, 0x01, 0x7d, 0x84, 0xf7, 0xbb]);
    }

    #[test]
    fn maximum_length_is_inclusive() {
        let mut bytes = [0u8; 16];
        // SAFETY: the entire array is initialized and exclusively borrowed.
        assert_eq!(unsafe { RustSmokeTransform(bytes.as_mut_ptr(), 16, 16) }, 0);
        assert_eq!(bytes, [1, 2, 4, 8, 1, 2, 4, 8, 1, 2, 4, 8, 1, 2, 4, 8]);
    }

    #[test]
    fn invalid_lengths_are_rejected_before_touching_memory() {
        let mut bytes = [0x55; 17];
        // SAFETY: both calls are rejected before accessing the pointer.
        unsafe {
            assert_eq!(RustSmokeTransform(bytes.as_mut_ptr(), 2, 1), -2);
            assert_eq!(RustSmokeTransform(bytes.as_mut_ptr(), 17, 17), -2);
            assert_eq!(RustSmokeTransform(null_mut(), u32::MAX, 0), -2);
        }
        assert_eq!(bytes, [0x55; 17]);
    }

    #[test]
    fn null_buffer_has_defined_statuses() {
        // SAFETY: a null pointer is never dereferenced.
        unsafe {
            assert_eq!(RustSmokeTransform(null_mut(), 0, 0), 0);
            assert_eq!(RustSmokeTransform(null_mut(), 1, 1), -1);
        }
    }
}
