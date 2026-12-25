#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use wince::io::ErrorKind;
use wince::sync::{Arc, Mutex};
use wince::thread;

#[wince::main]
fn main() {
    let mutex = Mutex::new(10u32);

    {
        let mut guard = mutex.lock().unwrap();
        *guard += 5;

        assert!(matches!(
            mutex.try_lock(),
            Err(error) if error.kind() == ErrorKind::WouldBlock
        ));
    }

    assert_eq!(*mutex.try_lock().unwrap(), 15);

    let counter = Arc::new(Mutex::new(0u32));
    let mut handles = Vec::new();

    for _ in 0..4 {
        let counter = Arc::clone(&counter);

        handles.push(thread::spawn(move || {
            for _ in 0..10_000 {
                *counter.lock().unwrap() += 1;
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(*counter.lock().unwrap(), 40_000);

    wince::message_box("Mutex tests passed!");
}
