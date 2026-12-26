use alloc::vec::Vec;
use wince::io::ErrorKind;
use wince::sync::{Arc, Condvar, Mutex, RwLock};
use wince::thread;
use wince::time::{Duration, Instant};

pub fn test_mutex() {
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
}

pub fn test_mutex_concurrent() {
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
}

pub fn test_condvar(count: usize) {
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

pub fn test_timeout() {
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

pub fn test_wait_while() {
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

pub fn test_timeout_notify() {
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

pub fn test_rwlock() {
    let lock = RwLock::new(42u32);

    let a = lock.read().unwrap();
    let b = lock.try_read().unwrap();

    assert_eq!(*a, 42);
    assert_eq!(*b, 42);

    assert!(matches!(
        lock.try_write(),
        Err(error) if error.kind() == ErrorKind::WouldBlock
    ));

    drop(a);
    drop(b);

    {
        let mut writer = lock.write().unwrap();
        *writer = 100;

        assert!(matches!(
            lock.try_read(),
            Err(error) if error.kind() == ErrorKind::WouldBlock
        ));

        assert!(matches!(
            lock.try_write(),
            Err(error) if error.kind() == ErrorKind::WouldBlock
        ));
    }

    assert_eq!(*lock.read().unwrap(), 100);
    *lock.try_write().unwrap() = 200;
    assert_eq!(*lock.read().unwrap(), 200);
}

pub fn test_rwlock_concurrent() {
    let shared = Arc::new(RwLock::new((0u32, 0u32)));
    let mut handles = Vec::new();

    for _ in 0..2 {
        let shared = Arc::clone(&shared);

        handles.push(thread::spawn(move || {
            for _ in 0..5_000 {
                let mut guard = shared.write().unwrap();

                guard.0 += 1;
                thread::yield_now();
                guard.1 += 1;
            }
        }));
    }

    for _ in 0..4 {
        let shared = Arc::clone(&shared);

        handles.push(thread::spawn(move || {
            for _ in 0..5_000 {
                let guard = shared.read().unwrap();

                assert_eq!(guard.0, guard.1);
                thread::yield_now();
                assert_eq!(guard.0, guard.1);
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(*shared.read().unwrap(), (10_000, 10_000));
}

pub fn test_once() {
    use core::sync::atomic::{AtomicUsize, Ordering};
    use wince::sync::Once;

    static INIT: Once = Once::new();
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    assert!(!INIT.is_completed());

    let mut handles = Vec::new();

    for _ in 0..8 {
        handles.push(thread::spawn(|| {
            INIT.call_once(|| {
                CALLS.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(50));
            });

            assert!(INIT.is_completed());
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

pub fn test_once_lock() {
    use alloc::string::String;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use wince::sync::OnceLock;

    static VALUE: OnceLock<String> = OnceLock::new();
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    assert!(VALUE.get().is_none());

    let mut handles = Vec::new();

    for _ in 0..8 {
        handles.push(thread::spawn(|| {
            let value = VALUE.get_or_init(|| {
                CALLS.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(50));
                String::from("Rust on Windows CE")
            });

            assert_eq!(value, "Rust on Windows CE");
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

pub fn test_once_values() {
    use wince::sync::OnceLock;
    let mut local = OnceLock::new();

    assert!(local.set(42u32).is_ok());
    assert_eq!(local.set(100), Err(100));

    *local.get_mut().unwrap() = 50;

    assert_eq!(local.take(), Some(50));
    assert!(local.get().is_none());

    assert!(local.set(200).is_ok());
    assert_eq!(local.into_inner(), Some(200));
}

pub fn test_once_drop() {
    use core::sync::atomic::{AtomicUsize, Ordering};
    use wince::sync::OnceLock;
    struct Probe<'a>(&'a AtomicUsize);

    impl Drop for Probe<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let drops = AtomicUsize::new(0);

    {
        let local = OnceLock::new();
        local.get_or_init(|| Probe(&drops));
    }

    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

pub fn test_mpsc() {
    use wince::sync::mpsc::*;

    let (_tx, rx) = channel::<u32>();

    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

    let start = Instant::now();

    assert_eq!(
        rx.recv_timeout(Duration::from_millis(100)),
        Err(RecvTimeoutError::Timeout)
    );

    assert!(start.elapsed() >= Duration::from_millis(100));
}

pub fn test_mpsc_fifo() {
    use wince::sync::mpsc::*;
    let (tx, rx) = channel::<u32>();
    for i in 0..100 {
        tx.send(i).unwrap();
    }

    for i in 0..100 {
        assert_eq!(rx.recv().unwrap(), i);
    }

    tx.send(42).unwrap();
    tx.send(43).unwrap();

    assert_eq!(rx.try_iter().sum::<u32>(), 85);

    drop(tx);

    assert_eq!(rx.recv(), Err(RecvError));
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));

    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)),
        Err(RecvTimeoutError::Disconnected)
    );
}

pub fn test_mpsc_disconnect() {
    use wince::sync::mpsc::*;
    let (tx, rx) = channel();

    drop(rx);

    assert_eq!(tx.send(42), Err(SendError(42)));
}

pub fn test_mpsc_delayed() {
    use wince::sync::mpsc::*;
    let (tx, rx) = channel();

    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        tx.send(123).unwrap();
    });

    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(123));

    handle.join().unwrap();
}

pub fn test_mpsc_concurrent() {
    use wince::sync::mpsc::channel;

    let (tx, rx) = channel();
    let mut handles = Vec::new();

    for producer in 0..4usize {
        let tx = tx.clone();

        handles.push(thread::spawn(move || {
            for i in 0..1000usize {
                tx.send(producer * 1000 + i).unwrap();
            }
        }));
    }

    drop(tx);

    let mut seen = [false; 4000];
    let mut count = 0;

    for value in rx {
        assert!(!seen[value]);
        seen[value] = true;
        count += 1;
    }

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(count, 4000);
    assert!(seen.iter().all(|value| *value));
}

pub fn test_bounded_channel() {
    use wince::sync::mpsc::{TryRecvError, TrySendError, sync_channel};

    let (tx, rx) = sync_channel(2);

    tx.send(1).unwrap();
    tx.send(2).unwrap();

    assert_eq!(tx.try_send(3), Err(TrySendError::Full(3)));
    assert_eq!(rx.recv().unwrap(), 1);

    tx.try_send(3).unwrap();

    assert_eq!(rx.recv().unwrap(), 2);
    assert_eq!(rx.recv().unwrap(), 3);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

    drop(tx);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
}

pub fn test_bounded_disconnect() {
    use wince::sync::mpsc::{SendError, TrySendError, sync_channel};
    let (tx, rx) = sync_channel(1);
    drop(rx);

    assert_eq!(tx.send(42), Err(SendError(42)));
    assert_eq!(tx.try_send(42), Err(TrySendError::Disconnected(42)));
}

pub fn test_bounded_concurrent() {
    use wince::sync::mpsc::{RecvTimeoutError, channel, sync_channel};

    let (tx, rx) = sync_channel(1);
    let (done_tx, done_rx) = channel();

    tx.send(1).unwrap();

    let worker = thread::spawn(move || {
        tx.send(2).unwrap();
        done_tx.send(()).unwrap();
    });

    assert_eq!(
        done_rx.recv_timeout(Duration::from_millis(100)),
        Err(RecvTimeoutError::Timeout)
    );

    assert_eq!(rx.recv().unwrap(), 1);
    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(rx.recv().unwrap(), 2);

    worker.join().unwrap();
}

pub fn test_bounded_blocked_drop() {
    use wince::sync::mpsc::{SendError, sync_channel};
    let (tx, rx) = sync_channel(1);
    tx.send(1).unwrap();

    let worker = thread::spawn(move || tx.send(2));

    thread::sleep(Duration::from_millis(100));
    drop(rx);

    assert_eq!(worker.join().unwrap(), Err(SendError(2)));
}

pub fn test_bounded_many() {
    use wince::sync::mpsc::sync_channel;
    let (tx, rx) = sync_channel(8);
    let mut workers = Vec::new();

    for producer in 0..4 {
        let tx = tx.clone();

        workers.push(thread::spawn(move || {
            for i in 0..1000 {
                tx.send(producer * 1000 + i).unwrap();
            }
        }));
    }

    drop(tx);

    let mut seen = [false; 4000];

    for value in rx {
        assert!(!seen[value]);
        seen[value] = true;
    }

    for worker in workers {
        worker.join().unwrap();
    }

    assert!(seen.iter().all(|value| *value));
}

pub fn test_rendezvous() {
    use wince::sync::mpsc::{RecvTimeoutError, TrySendError, channel, sync_channel};

    let (tx, rx) = sync_channel(0);

    assert_eq!(tx.try_send(42), Err(TrySendError::Full(42)));

    let (done_tx, done_rx) = channel();

    let worker = thread::spawn(move || {
        tx.send(42).unwrap();
        done_tx.send(()).unwrap();
    });

    assert_eq!(
        done_rx.recv_timeout(Duration::from_millis(100)),
        Err(RecvTimeoutError::Timeout)
    );

    assert_eq!(rx.recv().unwrap(), 42);

    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
}

pub fn test_rendezvous_disconnect() {
    use wince::sync::mpsc::{SendError, sync_channel};
    let (tx, rx) = sync_channel(0);

    let worker = thread::spawn(move || tx.send(99));

    thread::sleep(Duration::from_millis(100));
    drop(rx);

    assert_eq!(worker.join().unwrap(), Err(SendError(99)));
}

pub fn test_rendezvous_timeout() {
    use wince::sync::mpsc::{RecvTimeoutError, TrySendError, sync_channel};
    let (tx, rx) = sync_channel::<u32>(0);

    assert_eq!(
        rx.recv_timeout(Duration::from_millis(100)),
        Err(RecvTimeoutError::Timeout)
    );

    assert_eq!(tx.try_send(1), Err(TrySendError::Full(1)));
}

pub fn test_rendezvous_concurrent() {
    use wince::sync::mpsc::{TrySendError, sync_channel};

    let (tx, rx) = sync_channel(0);

    let worker = thread::spawn(move || rx.recv_timeout(Duration::from_secs(5)).unwrap());

    let start = Instant::now();

    loop {
        match tx.try_send(42) {
            Ok(()) => break,
            Err(TrySendError::Full(42)) => {
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::yield_now();
            }
            _ => panic!("unexpected send result"),
        }
    }

    assert_eq!(worker.join().unwrap(), 42);
}

pub fn test_rendezvous_many() {
    use wince::sync::mpsc::sync_channel;
    let (tx, rx) = sync_channel(0);
    let mut workers = Vec::new();

    for producer in 0..4 {
        let tx = tx.clone();

        workers.push(thread::spawn(move || {
            for i in 0..1000 {
                tx.send(producer * 1000 + i).unwrap();
            }
        }));
    }

    drop(tx);

    let mut seen = [false; 4000];

    for _ in 0..4000 {
        let value = rx.recv_timeout(Duration::from_secs(5)).unwrap();

        assert!(!seen[value]);
        seen[value] = true;
    }

    for worker in workers {
        worker.join().unwrap();
    }

    assert!(seen.iter().all(|value| *value));
    assert!(rx.recv().is_err());
}

pub fn test_rendezvous_race() {
    use wince::sync::mpsc::{RecvTimeoutError, TrySendError, sync_channel};

    for i in 0..100 {
        let (tx, rx) = sync_channel(0);

        let worker = thread::spawn(move || rx.recv_timeout(Duration::from_millis(10)));

        thread::sleep(Duration::from_millis(i % 20));

        let sent = tx.try_send(42);
        let received = worker.join().unwrap();

        match (sent, received) {
            (Ok(()), Ok(42)) => {}
            (Err(TrySendError::Full(42)), Err(RecvTimeoutError::Timeout)) => {}
            (Err(TrySendError::Disconnected(42)), Err(RecvTimeoutError::Timeout)) => {}
            _ => panic!("rendezvous race failed"),
        }
    }
}
