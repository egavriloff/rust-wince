#![no_std]
#![no_main]

use core::sync::atomic::{AtomicUsize, Ordering, fence};

#[wince::main]
fn main() {
    let value = AtomicUsize::new(10);

    assert_eq!(value.fetch_add(5, Ordering::SeqCst), 10);
    assert_eq!(value.fetch_sub(3, Ordering::SeqCst), 15);

    assert_eq!(
        value.compare_exchange(12, 42, Ordering::SeqCst, Ordering::SeqCst),
        Ok(12)
    );

    fence(Ordering::SeqCst);

    assert_eq!(value.load(Ordering::SeqCst), 42);

    wince::message_box("Atomic tests passed!");
}
