#![no_std]
#![no_main]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr;

unsafe extern "C" {
    fn GetProcessHeap() -> *mut c_void;

    fn HeapAlloc(heap: *mut c_void, flags: u32, size: usize) -> *mut c_void;

    fn HeapFree(heap: *mut c_void, flags: u32, memory: *mut c_void) -> i32;

    fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;

    fn GetTickCount() -> u32;
    fn Sleep(milliseconds: u32);
}

struct WinCeAllocator;

unsafe impl GlobalAlloc for WinCeAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let align = layout.align().max(core::mem::align_of::<usize>());

        let header = core::mem::size_of::<usize>();

        let Some(size) = layout
            .size()
            .max(1)
            .checked_add(align - 1)
            .and_then(|n| n.checked_add(header))
        else {
            return ptr::null_mut();
        };

        unsafe {
            let heap = GetProcessHeap();

            if heap.is_null() {
                return ptr::null_mut();
            }

            let raw = HeapAlloc(heap, 0, size).cast::<u8>();

            if raw.is_null() {
                return ptr::null_mut();
            }

            let start = raw.add(header);
            let aligned = start.add(start.align_offset(align));

            aligned.sub(header).cast::<*mut u8>().write(raw);

            aligned
        }
    }

    unsafe fn dealloc(&self, memory: *mut u8, _: Layout) {
        unsafe {
            let raw = memory
                .sub(core::mem::size_of::<usize>())
                .cast::<*mut u8>()
                .read();

            HeapFree(GetProcessHeap(), 0, raw.cast());
        }
    }
}

#[global_allocator]
static ALLOCATOR: WinCeAllocator = WinCeAllocator;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {
        unsafe { Sleep(1000) }
    }
}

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
        MessageBoxW(ptr::null_mut(), wide.as_ptr(), caption.as_ptr(), 0);
    }

    drop(wide);
    drop(text);
    drop(boxed);
    drop(values);

    0
}
