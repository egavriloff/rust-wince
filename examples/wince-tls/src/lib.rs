#![cfg_attr(target_arch = "arm", no_std)]

#[cfg(target_arch = "arm")]
extern crate wince_runtime;

/// CE loader entry. Runtime initialization is explicit through the exported ABI.
#[unsafe(no_mangle)]
pub extern "system" fn dll_entry(
    _: *mut core::ffi::c_void,
    _: u32,
    _: *mut core::ffi::c_void,
) -> i32 {
    1
}
