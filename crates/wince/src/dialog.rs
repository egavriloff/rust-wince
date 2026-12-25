use crate::ffi::WideCString;
use core::ptr;

use wince_sys::coredll::{MB_OK, MessageBoxW};

pub fn message_box(message: &str) -> i32 {
    let Some(text) = WideCString::new(message) else {
        return 0;
    };

    let caption = [82u16, 117, 115, 116, 0];

    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK) }
}
