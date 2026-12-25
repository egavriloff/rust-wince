#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use wince::io::ErrorKind;
use wince::sync::{Arc, Condvar, Mutex};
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

    test_condvar(1);
    test_condvar(4);

    wince::message_box("Mutex and Condvar tests passed!");
}

fn test_condvar(count: usize) {
    let shared = Arc::new((Mutex::new((0usize, false)), Condvar::new(), Condvar::new()));

    let mut handles = Vec::new();

    for _ in 0..count {
        let shared = Arc::clone(&shared);

        handles.push(thread::spawn(move || {
            let (mutex, ready, wake) = &*shared;
            let mut guard = mutex.lock().unwrap();

            guard.0 += 1;
            ready.notify_one().unwrap();

            while !guard.1 {
                guard = wake.wait(guard).unwrap();
            }

            42u32
        }));
    }

    let (mutex, ready, wake) = &*shared;
    let mut guard = mutex.lock().unwrap();

    while guard.0 != count {
        guard = ready.wait(guard).unwrap();
    }

    guard.1 = true;

    if count == 1 {
        wake.notify_one().unwrap();
    } else {
        wake.notify_all().unwrap();
    }

    drop(guard);

    for handle in handles {
        assert_eq!(handle.join().unwrap(), 42);
    }
}
