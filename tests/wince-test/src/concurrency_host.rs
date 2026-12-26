//! Exercise portable synchronization and the SDK key registry. Substitute CE TLS,
//! thread creation failure, last error and sleep. No CE critical section is initialized here.
use crate::{
    sync::{LazyLock, Once, OnceLock},
    thread,
};
use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicUsize, Ordering},
};

#[unsafe(no_mangle)]
extern "system" fn Sleep(ms: u32) {
    std::thread::sleep(std::time::Duration::from_millis(ms.into()))
}
#[unsafe(no_mangle)]
extern "system" fn DeleteCriticalSection(_: *mut wince_sys::sync::CRITICAL_SECTION) {
    unreachable!()
}

std::thread_local! {static SLOT:Cell<*mut core::ffi::c_void>=Cell::new(core::ptr::null_mut());}
#[unsafe(no_mangle)]
extern "system" fn TlsCall(op: u32, val: u32) -> u32 {
    assert_eq!((op, val), (0, 0));
    7
}
#[unsafe(no_mangle)]
extern "system" fn TlsGetValue(i: u32) -> *mut core::ffi::c_void {
    assert_eq!(i, 7);
    SLOT.get()
}
#[unsafe(no_mangle)]
extern "system" fn TlsSetValue(i: u32, p: *mut core::ffi::c_void) -> i32 {
    assert_eq!(i, 7);
    SLOT.set(p);
    1
}
#[unsafe(no_mangle)]
extern "system" fn SetLastError(e: u32) {
    ERROR.set(e)
}
#[unsafe(no_mangle)]
extern "system" fn GetLastError() -> u32 {
    ERROR.get()
}

#[test]
fn once_and_lazy_publication() {
    let calls = AtomicUsize::new(0);
    let value = LazyLock::new(|| {
        calls.fetch_add(1, Ordering::Relaxed);
        String::from("published")
    });
    let once = Once::new();
    let cell = OnceLock::new();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                assert_eq!(LazyLock::force(&value), "published");
                once.wait_force();
                assert_eq!(cell.wait(), &42);
            });
        }
        once.call_once_force(|state| assert!(!state.is_poisoned()));
        cell.set(42).unwrap();
    });
    assert_eq!(calls.into_inner(), 1);
    assert_eq!(cell.clone().into_inner(), Some(42));
}

#[test]
fn lazy_exclusive_and_drop() {
    let drops = Cell::new(0);
    struct Count<'a>(&'a Cell<usize>);
    impl Drop for Count<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let capture = Count(&drops);
    drop(LazyLock::new(move || capture));
    assert_eq!(drops.get(), 1);
    let mut lazy = LazyLock::new(|| Count(&drops));
    assert!(LazyLock::get_mut(&mut lazy).is_none());
    LazyLock::force_mut(&mut lazy);
    assert!(LazyLock::get(&lazy).is_some());
    drop(lazy);
    assert_eq!(drops.get(), 2);
}

#[test]
fn tls_registry() {
    crate::thread_local! {
        static N:Cell<u32>=const {Cell::new(3)};
        static SKIP:RefCell<String>=panic!("set must bypass initialization");
        static RECURSIVE:bool=RECURSIVE.try_with(|_|()).is_err() && N.get()==3;
    }
    let ids = std::thread::scope(|s| {
        let run = || {
            assert!(RECURSIVE.with(|x| *x));
            N.set(9);
            assert_eq!(N.take(), 9);
            SKIP.set(String::from("ok"));
            assert_eq!(SKIP.take(), "ok");
            thread::current().id()
        };
        let a = s.spawn(run);
        let b = s.spawn(run);
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_ne!(ids.0, ids.1);
}
#[unsafe(no_mangle)]
extern "system" fn CloseHandle(handle: wince_sys::types::HANDLE) -> i32 {
    crate::process_host::close(handle)
}

// Reject creation after ownership has crossed the raw pointer boundary.
#[unsafe(no_mangle)]
extern "system" fn CreateThread(
    _: wince_sys::types::LPSECURITY_ATTRIBUTES,
    size: u32,
    _: wince_sys::thread::LPTHREAD_START_ROUTINE,
    _: wince_sys::types::LPVOID,
    flags: u32,
    _: *mut u32,
) -> wince_sys::types::HANDLE {
    assert_eq!((size, flags), (262144, 0x10000));
    ERROR.set(8);
    core::ptr::null_mut()
}
std::thread_local! { static ERROR:Cell<u32>=Cell::new(0); }
#[test]
fn failed_creation_reclaims_capture() {
    struct Owned(std::sync::Arc<()>);
    impl Drop for Owned {
        fn drop(&mut self) {
            ERROR.set(99);
        }
    }
    let owned = Owned(std::sync::Arc::new(()));
    let weak = std::sync::Arc::downgrade(&owned.0);
    let result = thread::Builder::new()
        .stack_size(262144)
        .spawn(move || drop(owned));
    assert_eq!(result.err().unwrap().raw_os_error(), Some(8));
    assert!(weak.upgrade().is_none());
    assert_eq!(ERROR.get(), 99);
}
