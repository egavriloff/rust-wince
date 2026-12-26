use alloc::boxed::Box;
use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ops::{Deref, DerefMut};

use crate::io::{ErrorKind, Result};
use wince_sys::sync::*;

struct Raw {
    raw: Option<Box<UnsafeCell<MaybeUninit<CRITICAL_SECTION>>>>,
    locked: UnsafeCell<bool>,
}

/// The first use initializes a boxed CE critical section. Even try_lock may
/// wait for that initialization. Recursive locking returns WouldBlock.
pub struct Mutex<T> {
    raw: super::OnceLock<Raw>,
    value: UnsafeCell<T>,
}

// The stable boxed section serializes access, including to the recursion flag.
unsafe impl<T: Send> Send for Mutex<T> {}
unsafe impl<T: Send> Sync for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self {
            raw: super::OnceLock::new(),
            value: UnsafeCell::new(value),
        }
    }

    fn section(&self) -> &Raw {
        self.raw.get_or_init(|| {
            let raw = Box::new(UnsafeCell::new(MaybeUninit::uninit()));

            // SAFETY: fresh aligned storage stays boxed through deletion.
            unsafe {
                InitializeCriticalSection(raw.get().cast());
            }

            Raw {
                raw: Some(raw),
                locked: UnsafeCell::new(false),
            }
        })
    }

    fn raw(&self) -> LPCRITICAL_SECTION {
        self.section().raw.as_ref().unwrap().get().cast()
    }

    pub fn lock(&self) -> Result<MutexGuard<'_, T>> {
        unsafe { EnterCriticalSection(self.raw()) };
        self.acquire()
    }

    pub fn try_lock(&self) -> Result<MutexGuard<'_, T>> {
        if unsafe { TryEnterCriticalSection(self.raw()) } == 0 {
            return Err(ErrorKind::WouldBlock.into());
        }

        self.acquire()
    }

    fn acquire(&self) -> Result<MutexGuard<'_, T>> {
        unsafe {
            if *self.section().locked.get() {
                LeaveCriticalSection(self.raw());
                return Err(ErrorKind::WouldBlock.into());
            }

            *self.section().locked.get() = true;
        }

        Ok(MutexGuard {
            mutex: self,
            marker: PhantomData,
        })
    }

    /// Panics terminate the process, so a lock cannot survive a panic poisoned.
    pub fn is_poisoned(&self) -> bool {
        false
    }
    pub fn clear_poison(&self) {}

    pub fn into_inner(self) -> Result<T> {
        Ok(self.value.into_inner())
    }

    pub fn get_mut(&mut self) -> Result<&mut T> {
        Ok(self.value.get_mut())
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        if *self.locked.get_mut() {
            if let Some(raw) = self.raw.take() {
                core::mem::forget(raw);
            }
        } else {
            // SAFETY: exclusive drop, initialized section and no live owner.
            unsafe { DeleteCriticalSection(self.raw.as_ref().unwrap().get().cast()) };
        }
    }
}

pub struct MutexGuard<'a, T> {
    mutex: &'a Mutex<T>,
    marker: PhantomData<*mut ()>,
}

unsafe impl<T: Sync> Sync for MutexGuard<'_, T> {}

impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { &*self.mutex.value.get() }
    }
}

impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.mutex.value.get() }
    }
}

impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        unsafe {
            *self.mutex.section().locked.get() = false;
            LeaveCriticalSection(self.mutex.raw());
        }
    }
}

impl<'a, T> MutexGuard<'a, T> {
    pub(super) fn mutex(&self) -> &'a Mutex<T> {
        self.mutex
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}
impl<T> From<T> for Mutex<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}
