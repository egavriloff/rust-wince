#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use wince::io::ErrorKind;
use wince::sync::{Arc, Condvar, Mutex};
use wince::thread;
use wince::time::{Duration, Instant};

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

    test_timeout();
    test_wait_while();
    test_timeout_notify();

    wince::message_box("All synchronization tests passed!");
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

fn test_timeout() {
    let mutex = Mutex::new(false);
    let condvar = Condvar::new();

    let start = Instant::now();

    let (guard, result) = condvar
        .wait_timeout(mutex.lock().unwrap(), Duration::from_millis(100))
        .unwrap();

    assert!(result.timed_out());
    assert!(start.elapsed() >= Duration::from_millis(100));
    assert!(!*guard);

    let (guard, result) = condvar.wait_timeout(guard, Duration::ZERO).unwrap();

    assert!(result.timed_out());

    let (guard, result) = condvar
        .wait_timeout_while(guard, Duration::from_millis(100), |ready| !*ready)
        .unwrap();

    assert!(result.timed_out());
    assert!(!*guard);
}

fn test_wait_while() {
    let mutex = Mutex::new(true);
    let condvar = Condvar::new();

    let guard = condvar
        .wait_while(mutex.lock().unwrap(), |ready| !*ready)
        .unwrap();

    assert!(*guard);

    let (guard, result) = condvar
        .wait_timeout_while(guard, Duration::ZERO, |ready| !*ready)
        .unwrap();

    assert!(!result.timed_out());
    assert!(*guard);
}

fn test_timeout_notify() {
    let shared = Arc::new((Mutex::new(false), Condvar::new()));

    let worker = Arc::clone(&shared);
    let (mutex, condvar) = &*shared;
    let guard = mutex.lock().unwrap();

    let handle = thread::spawn(move || {
        let (mutex, condvar) = &*worker;

        *mutex.lock().unwrap() = true;
        condvar.notify_one().unwrap();
    });

    let (guard, result) = condvar
        .wait_timeout_while(guard, Duration::from_secs(5), |ready| !*ready)
        .unwrap();

    assert!(!result.timed_out());
    assert!(*guard);

    drop(guard);
    handle.join().unwrap();
}
