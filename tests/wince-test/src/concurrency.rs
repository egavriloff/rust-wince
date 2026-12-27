use alloc::{string::String, sync::Arc};
use core::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicUsize, Ordering::*},
};
use wince::{
    io::ErrorKind,
    sync::{Barrier, LazyLock, Mutex, Once, OnceLock, RwLock, RwLockWriteGuard},
    thread::{self, Builder},
    time::{Duration, Instant},
};

// Each function runs in a separate supervised child, including the blocking
// API probes. Polling has a shorter deadline than the supervisor's kill budget.
pub fn identity() {
    let me = thread::current();
    assert_eq!(me.id(), thread::current().id());
    let h = Builder::new()
        .name("worker λ".into())
        .spawn(|| {
            thread::park();
            thread::current()
        })
        .unwrap();
    let t = h.thread().clone();
    assert!(t.id() != me.id());
    assert_eq!(t.name(), Some("worker λ"));
    assert!(!h.is_finished());
    t.unpark();
    let start = Instant::now();
    while !h.is_finished() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(1));
    }
    let returned = h.join().unwrap();
    assert_eq!(returned.id(), t.id());
    assert_eq!(returned.name(), t.name());
    assert!(thread::spawn(|| thread::current().id()).join().unwrap() != t.id());
}

#[cfg(target_arch = "arm")]
pub fn stack() {
    Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            super::stack_alignment();
            assert_eq!(thread::current().name(), None);
        })
        .unwrap()
        .join()
        .unwrap();
}

pub fn rejected() {
    for b in [
        Builder::new().name("bad\0name".into()),
        Builder::new().stack_size(usize::MAX),
    ] {
        let captured = Arc::new(());
        let weak = Arc::downgrade(&captured);
        let result = b.spawn(move || captured);
        assert_eq!(result.err().unwrap().kind(), ErrorKind::InvalidInput);
        assert!(weak.upgrade().is_none());
    }
}

pub fn tokens() {
    let t = thread::current();
    t.unpark();
    t.unpark();
    thread::park();
    let start = Instant::now();
    thread::park_timeout(Duration::from_millis(10));
    assert!(start.elapsed() >= Duration::from_millis(10));
    t.unpark();
    thread::park_timeout(Duration::ZERO);
    let start = Instant::now();
    thread::park_timeout(Duration::from_millis(5));
    assert!(start.elapsed() >= Duration::from_millis(5));
}

pub fn race() {
    for _ in 0..12 {
        let t = thread::current();
        let h = thread::spawn(move || {
            thread::sleep(Duration::from_millis(1));
            t.unpark();
        });
        thread::park_timeout(Duration::from_millis(1));
        h.join().unwrap();
        // Drain a late notification. No stale event may wake the next wait.
        thread::park_timeout(Duration::ZERO);
        let start = Instant::now();
        thread::park_timeout(Duration::from_millis(2));
        assert!(start.elapsed() >= Duration::from_millis(2));
    }
}

pub fn scoped() {
    let mut a = 0;
    let mut b = 0;
    let text = String::from("borrowed");
    let value = thread::scope(|s| {
        drop(s.spawn(|| {
            s.spawn(|| a = 7);
        }));
        core::mem::forget(s.spawn(|| b = 9));
        let h = Builder::new()
            .name("scope".into())
            .spawn_scoped(s, || text.as_str())
            .unwrap();
        assert_eq!(h.thread().name(), Some("scope"));
        let _ = h.is_finished();
        h.join().unwrap()
    });
    assert_eq!((a, b, value), (7, 9, "borrowed"));
}

pub fn generations() {
    let barrier = Barrier::new(3);
    let leaders = AtomicUsize::new(0);
    let writes = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                for generation in 1..=16 {
                    writes.fetch_add(1, Relaxed);
                    if barrier.wait().is_leader() {
                        leaders.fetch_add(1, Relaxed);
                    }
                    assert_eq!(writes.load(Relaxed), generation * 3);
                    barrier.wait();
                }
            });
        }
    });
    assert_eq!(leaders.into_inner(), 16);
    assert!(Barrier::new(1).wait().is_leader());
}

pub fn lazy() {
    let calls = AtomicUsize::new(0);
    let mut lazy = LazyLock::new(|| {
        calls.fetch_add(1, Relaxed);
        String::from("initialized")
    });
    let gate = Barrier::new(4);
    assert!(LazyLock::get(&lazy).is_none());
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                gate.wait();
                assert_eq!(LazyLock::force(&lazy).as_str(), "initialized");
            });
        }
    });
    assert_eq!(calls.load(Relaxed), 1);
    LazyLock::force_mut(&mut lazy).push('!');
    assert_eq!(
        LazyLock::get_mut(&mut lazy).unwrap().as_str(),
        "initialized!"
    );
}

pub fn waits() {
    let once = Once::new();
    let cell = OnceLock::new();
    thread::scope(|s| {
        s.spawn(|| {
            once.wait();
            once.wait_force();
            assert_eq!(cell.wait(), &[42, 84]);
        });
        once.call_once_force(|state| assert!(!state.is_poisoned()));
        once.call_once_force(|_| panic!("repeated initializer"));
        cell.set([42, 84]).unwrap();
    });
    assert!(cell == cell.clone());
    assert_eq!(cell.into_inner(), Some([42, 84]));
}

pub fn extraction() {
    let m = Mutex::from(String::from("owned"));
    m.lock().unwrap().push('!');
    assert!(!m.is_poisoned());
    let rw = RwLock::from(m.into_inner().unwrap());
    let mut w = rw.write().unwrap();
    w.push('?');
    let r = RwLockWriteGuard::downgrade(w);
    assert!(rw.try_write().is_err());
    assert_eq!(rw.try_read().unwrap().as_str(), r.as_str());
    drop(r);
    assert_eq!(rw.into_inner().unwrap().as_str(), "owned!?");
}

static DROPS: AtomicUsize = AtomicUsize::new(0);
struct Probe;
impl Drop for Probe {
    fn drop(&mut self) {
        assert!(PROBE.try_with(|_| ()).is_err());
        assert!(VALUE.try_with(|_| ()).is_err());
        assert_eq!(thread::current().name(), Some("teardown"));
        DROPS.fetch_add(1, Relaxed);
    }
}
wince::thread_local! {
    static VALUE: Cell<usize> = const { Cell::new(4) };
    static LOG: RefCell<String> = RefCell::new(String::new());
    static PROBE: Probe = Probe;
    static CHECK: bool = CHECK.try_with(|_|()).is_err() && VALUE.get()==4;
    static SKIP: Cell<usize> = panic!("set initialized the key");
}

pub fn isolation() {
    VALUE.set(8);
    let gate = Barrier::new(2);
    thread::scope(|s| {
        for i in 1..=2 {
            let gate = &gate;
            s.spawn(move || {
                assert!(CHECK.with(|v| *v));
                VALUE.set(i);
                LOG.with_borrow_mut(|v| v.push('a'));
                gate.wait();
                assert_eq!(VALUE.replace(9), i);
                assert_eq!(LOG.take().as_str(), "a");
                SKIP.set(i);
                SKIP.update(|v| v + 1);
                assert_eq!(SKIP.get(), i + 1);
            });
        }
    });
    assert_eq!(VALUE.get(), 8);
    assert!(LOG.with_borrow(|v| v.is_empty()));
}

pub fn destruction() {
    for n in 1..=8 {
        Builder::new()
            .name("teardown".into())
            .spawn(|| {
                PROBE.with(|p| PROBE.with(|q| assert!(core::ptr::eq(p, q))));
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(DROPS.load(Relaxed), n);
    }
}
