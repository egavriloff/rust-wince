use core::alloc::{GlobalAlloc, Layout};
use core::ptr;

use wince_sys::coredll::{GetProcessHeap, HeapAlloc, HeapFree};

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
