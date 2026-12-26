//! One CE slot per process. Only SDK workers have a reliable return hook.
//! Main and foreign threads retain their state. Forced exits skip destruction.
use super::Thread;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::{
    any::Any,
    cell::{Cell, RefCell},
    fmt,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessError(());
impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("thread local unavailable")
    }
}
impl core::error::Error for AccessError {}

struct Entry {
    key: usize,
    // None reserves the key while its initializer runs.
    value: Option<Rc<dyn Any>>,
}
struct State {
    thread: Thread,
    entries: RefCell<Option<Vec<Entry>>>,
}
impl State {
    fn new(thread: Thread) -> Self {
        Self {
            thread,
            entries: RefCell::new(Some(Vec::new())),
        }
    }
    fn destroy(&self) {
        // Disable all keys before any user Drop. current() remains available.
        let entries = self.entries.borrow_mut().take();
        drop(entries);
    }
}

mod slot {
    use super::*;
    use crate::{
        io::{ErrorKind, Result},
        sync::OnceLock,
    };
    use wince_sys::{
        coredll::{GetLastError, SetLastError},
        thread::*,
    };

    pub(crate) fn index() -> Result<u32> {
        // Never free/recycle this index while a thread might still use it.
        static INDEX: OnceLock<u32> = OnceLock::new();
        // SAFETY: CE inline TlsAlloc takes no pointer arguments.
        let i = *INDEX.get_or_init(|| unsafe { TlsCall(TLS_FUNCALLOC, 0) });
        if i == TLS_OUT_OF_INDEXES {
            Err(ErrorKind::Other.into())
        } else {
            Ok(i)
        }
    }

    fn install(i: u32, t: Thread) -> *mut State {
        let p = Box::into_raw(Box::new(State::new(t)));
        // SAFETY: valid process slot, exclusively owned by this thread.
        if unsafe { TlsSetValue(i, p.cast()) } == 0 {
            // SAFETY: installation failed, ownership never transferred.
            unsafe { drop(Box::from_raw(p)) };
            return core::ptr::null_mut();
        }
        p
    }

    pub(super) fn with<R>(f: impl FnOnce(&State) -> R) -> core::result::Result<R, AccessError> {
        let i = index().map_err(|_| AccessError(()))?;
        // SAFETY: the process owns i. Distinguish an empty slot from failure.
        let mut p = unsafe {
            SetLastError(0);
            let p = TlsGetValue(i).cast::<State>();
            if p.is_null() && GetLastError() != 0 {
                return Err(AccessError(()));
            }
            p
        };
        if p.is_null() {
            p = install(i, Thread::new(None));
        }
        // SAFETY: this thread alone owns the box until after all callbacks.
        unsafe { p.as_ref() }.map(f).ok_or(AccessError(()))
    }

    pub(crate) fn worker<R>(i: u32, t: Thread, f: impl FnOnce() -> R) -> R {
        let p = install(i, t);
        assert!(!p.is_null(), "worker TLS installation failed");
        let result = f();
        // SAFETY: worker is the outermost frame. Keep the slot valid through
        // destructors, then unlink it before reclaiming the unique allocation.
        unsafe {
            (*p).destroy();
            assert!(TlsSetValue(i, core::ptr::null_mut()) != 0);
            drop(Box::from_raw(p));
        }
        result
    }
}
pub(super) use slot::{index, worker};

pub(super) fn current() -> Thread {
    slot::with(|s| s.thread.clone()).expect("thread TLS unavailable")
}

/// A static key. Recursive initialization and access during teardown return
/// AccessError from try_with and panic from with. Values need not be Send.
pub struct LocalKey<T: 'static> {
    init: fn() -> T,
}
impl<T: 'static> LocalKey<T> {
    #[doc(hidden)]
    pub const fn new(init: fn() -> T) -> Self {
        Self { init }
    }

    fn value(&'static self, initial: &mut Option<T>) -> Result<Rc<dyn Any>, AccessError> {
        let key = self as *const Self as usize;
        slot::with(|state| {
            let index = {
                let mut entries = state.entries.borrow_mut();
                let entries = entries.as_mut().ok_or(AccessError(()))?;
                if let Some(e) = entries.iter().find(|e| e.key == key) {
                    return e.value.clone().ok_or(AccessError(()));
                }
                entries.push(Entry { key, value: None });
                entries.len() - 1
            };
            // No registry borrow across user code. Nested initializers may
            // append entries or relocate the vector, but never remove entries.
            let value: Rc<dyn Any> = Rc::new(initial.take().unwrap_or_else(self.init));
            state.entries.borrow_mut().as_mut().unwrap()[index].value = Some(value.clone());
            Ok(value)
        })?
    }

    pub fn try_with<F: FnOnce(&T) -> R, R>(&'static self, f: F) -> Result<R, AccessError> {
        let value = self.value(&mut None)?;
        Ok(f(value.downcast_ref().unwrap()))
    }
    pub fn with<F: FnOnce(&T) -> R, R>(&'static self, f: F) -> R {
        self.try_with(f).expect("thread local unavailable")
    }
}

impl<T: 'static> LocalKey<Cell<T>> {
    pub fn update(&'static self, f: impl FnOnce(T) -> T)
    where
        T: Copy,
    {
        self.with(|cell| cell.update(f))
    }
    pub fn set(&'static self, value: T) {
        let mut initial = Some(Cell::new(value));
        let cell = self.value(&mut initial).unwrap();
        if let Some(value) = initial {
            cell.downcast_ref::<Cell<T>>()
                .unwrap()
                .set(value.into_inner());
        }
    }
    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(Cell::get)
    }
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(Cell::take)
    }
    pub fn replace(&'static self, value: T) -> T {
        self.with(|c| c.replace(value))
    }
}
impl<T: 'static> LocalKey<RefCell<T>> {
    pub fn with_borrow<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        self.with(|c| f(&c.borrow()))
    }
    pub fn with_borrow_mut<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
        self.with(|c| f(&mut c.borrow_mut()))
    }
    pub fn set(&'static self, value: T) {
        let mut initial = Some(RefCell::new(value));
        let cell = self.value(&mut initial).unwrap();
        if let Some(value) = initial {
            cell.downcast_ref::<RefCell<T>>()
                .unwrap()
                .replace(value.into_inner());
        }
    }
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(RefCell::take)
    }
    pub fn replace(&'static self, value: T) -> T {
        self.with(|c| c.replace(value))
    }
}

/// Declare lazily initialized per-thread values, including const expressions.
/// Only normal SDK worker return runs destructors. Main and foreign threads
/// retain their values, and process termination skips cleanup.
#[macro_export]
macro_rules! thread_local {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis static $name:$crate::thread::LocalKey<$ty> =
            $crate::thread::LocalKey::new(||$init);
        $($crate::thread_local!($($rest)*);)?
    };
}

#[cfg(test)]
#[test]
fn worker_teardown() {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static DROPS: AtomicUsize = AtomicUsize::new(0);
    struct Guard;
    crate::thread_local! {static KEY:Guard=Guard;}
    impl Drop for Guard {
        fn drop(&mut self) {
            assert!(KEY.try_with(|_| ()).is_err());
            DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }
    for _ in 0..2 {
        worker(index().unwrap(), Thread::new(None), || KEY.with(|_| ()));
    }
    assert_eq!(DROPS.load(Ordering::Relaxed), 2);
}
