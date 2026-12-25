#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};
use wince::thread;

#[wince::main]
fn main() {
    let handle = thread::spawn(|| 21 * 2);
    assert_eq!(handle.join().unwrap(), 42);

    let text = String::from("Windows CE");
    let handle = thread::spawn(move || text);
    assert_eq!(handle.join().unwrap(), "Windows CE");

    let counter = Arc::new(AtomicUsize::new(0));

    let a = Arc::clone(&counter);
    let b = Arc::clone(&counter);

    let first = thread::spawn(move || {
        for _ in 0..10_000 {
            a.fetch_add(1, Ordering::SeqCst);
        }
    });

    let second = thread::spawn(move || {
        for _ in 0..10_000 {
            b.fetch_add(1, Ordering::SeqCst);
        }
    });

    first.join().unwrap();
    second.join().unwrap();

    assert_eq!(counter.load(Ordering::SeqCst), 20_000);
    assert_eq!(Arc::strong_count(&counter), 1);

    wince::message_box("Thread tests passed!");
}
