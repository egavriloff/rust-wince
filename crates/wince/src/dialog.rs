use alloc::vec::Vec;
use core::ptr;

use wince_sys::coredll::{MessageBoxW, MB_OK};

pub fn message_box(message: &str) -> i32 {
    let text: Vec<u16> = message.encode_utf16().chain(core::iter::once(0)).collect();

    let caption = [82u16, 117, 115, 116, 0];

    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK) }
}
