#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::{self, Write};
use core::panic::PanicInfo;

unsafe extern "C" {
    fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;

    fn Sleep(milliseconds: u32);
    fn GetTickCount() -> u32;
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {
        unsafe { Sleep(1000) }
    }
}

struct TextBuffer {
    data: [u16; 256],
    len: usize,
}

impl TextBuffer {
    fn new() -> Self {
        Self {
            data: [0; 256],
            len: 0,
        }
    }
}

impl Write for TextBuffer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for unit in text.encode_utf16() {
            if self.len >= self.data.len() - 1 {
                return Err(fmt::Error);
            }

            self.data[self.len] = unit;
            self.len += 1;
        }

        self.data[self.len] = 0;
        Ok(())
    }
}

#[inline(never)]
fn calculate(seed: u32) -> u32 {
    let mut values = [0u32; 16];

    for (i, value) in values.iter_mut().enumerate() {
        *value = seed.wrapping_add(i as u32) % 100;
    }

    values.iter().sum()
}

#[unsafe(no_mangle)]
pub extern "C" fn entry() -> u32 {
    let ticks = unsafe { GetTickCount() };
    let seed = ticks % 100;
    let result = calculate(seed);

    let mut text = TextBuffer::new();

    let _ = write!(
        text,
        "Rust runtime test\n\n\
         Uptime: {} ms\n\
         Seed: {}\n\
         Sum: {}\n\
         Status: OK",
        ticks, seed, result,
    );

    let caption = [82u16, 117, 115, 116, 0];

    unsafe {
        MessageBoxW(
            core::ptr::null_mut(),
            text.data.as_ptr(),
            caption.as_ptr(),
            0,
        );
    }

    0
}
