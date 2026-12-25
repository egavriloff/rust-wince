#![no_std]

extern crate alloc;

use alloc::vec;
use wince::ffi::{WideCStr, WideCString};

#[wince::main]
fn main() {
    let text = WideCString::new("Hello").unwrap();
    assert_eq!(text.len(), 5);
    assert_eq!(text.to_string().unwrap(), "Hello");
    assert_eq!(text.as_slice_with_nul()[5], 0);

    let text = WideCString::new("Привет").unwrap();
    assert_eq!(text.len(), 6);
    assert_eq!(text.to_string().unwrap(), "Привет");

    let text = WideCString::new("😀").unwrap();
    assert_eq!(text.len(), 2);
    assert_eq!(text.as_slice(), &[0xD83D, 0xDE00]);
    assert_eq!(text.to_string().unwrap(), "😀");

    let empty = WideCString::new("").unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.as_slice_with_nul(), &[0]);

    assert!(WideCString::new("a\0b").is_none());
    assert!(WideCString::from_vec(vec![65, 0]).is_none());

    assert!(WideCStr::from_slice_with_nul(&[]).is_none());
    assert!(WideCStr::from_slice_with_nul(&[65]).is_none());
    assert!(WideCStr::from_slice_with_nul(&[65, 0, 0]).is_none());

    let borrowed = WideCStr::from_slice_with_nul(&[65, 66, 0]).unwrap();
    assert_eq!(borrowed.to_string().unwrap(), "AB");

    let invalid = WideCString::from_vec(vec![0xD800]).unwrap();
    assert!(invalid.to_string().is_err());
    assert_eq!(invalid.to_string_lossy(), "\u{FFFD}");

    let owned = WideCString::from_vec_with_nul(vec![65, 0]).unwrap();
    assert_eq!(owned.clone().into_vec(), vec![65]);
    assert_eq!(owned.into_vec_with_nul(), vec![65, 0]);

    let text = WideCString::new("Pointer").unwrap();
    assert_eq!(unsafe { *text.as_ptr() }, 80);

    let buffer = [65, 66, 0, 67, 0];
    let wide = WideCStr::from_slice_until_nul(&buffer).unwrap();

    assert_eq!(wide.as_slice(), &[65, 66]);
    assert_eq!(wide.as_slice_with_nul(), &[65, 66, 0]);

    assert!(WideCStr::from_slice_until_nul(&[]).is_none());
    assert!(WideCStr::from_slice_until_nul(&[65]).is_none());
    assert!(WideCStr::from_slice_until_nul(&[0, 65]).unwrap().is_empty());

    wince::message_box("All FFI tests passed!");
}
