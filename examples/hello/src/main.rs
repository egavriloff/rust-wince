#![no_std]
#![no_main]

extern crate alloc;
extern crate wince_runtime;

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use core::ptr;

use wince_sys::coredll::{GetTickCount, MB_OK, MessageBoxW};

#[unsafe(no_mangle)]
pub extern "C" fn entry() -> u32 {
    let ticks = unsafe { GetTickCount() };

    let mut values = Vec::new();

    for i in 1..=100u32 {
        values.push(i);
    }

    let sum: u32 = values.iter().sum();
    let boxed = Box::new(sum);

    let text = format!(
        "Rust heap test\n\n\
         Uptime: {} ms\n\
         Vec length: {}\n\
         Vec capacity: {}\n\
         Box value: {}\n\
         Status: OK",
        ticks,
        values.len(),
        values.capacity(),
        *boxed,
    );

    let wide: Vec<u16> = text.encode_utf16().chain(core::iter::once(0)).collect();

    let caption = [82u16, 117, 115, 116, 0];

    unsafe {
        MessageBoxW(ptr::null_mut(), wide.as_ptr(), caption.as_ptr(), MB_OK);
    }

    0
}
