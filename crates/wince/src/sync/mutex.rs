use alloc::boxed::Box;
use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ops::{Deref, DerefMut};

use crate::io::{ErrorKind, Result};
use wince_sys::sync::*;

pub struct Mutex<T> {
    raw: Option<Box<UnsafeCell<MaybeUninit<CRITICAL_SECTION>>>>,
    locked: UnsafeCell<bool>,
    value: UnsafeCell<T>,
}

unsafe impl<T: Send> Send for Mutex<T> {}
unsafe impl<T: Send> Sync for Mutex<T> {}

impl<T> Mutex<T> {
    pub fn new(value: T) -> Self {
        let raw = Box::new(UnsafeCell::new(MaybeUninit::uninit()));

        unsafe {
            InitializeCriticalSection(raw.get().cast());
        }

        Self {
            raw: Some(raw),
            locked: UnsafeCell::new(false),
            value: UnsafeCell::new(value),
        }
    }

    fn raw(&self) -> LPCRITICAL_SECTION {
        self.raw.as_ref().unwrap().get().cast()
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
            if *self.locked.get() {
                LeaveCriticalSection(self.raw());
                return Err(ErrorKind::WouldBlock.into());
            }

            *self.locked.get() = true;
        }

        Ok(MutexGuard {
            mutex: self,
            marker: PhantomData,
        })
    }

    pub fn get_mut(&mut self) -> Result<&mut T> {
        Ok(self.value.get_mut())
    }
}

impl<T> Drop for Mutex<T> {
    fn drop(&mut self) {
        if *self.locked.get_mut() {
            if let Some(raw) = self.raw.take() {
                core::mem::forget(raw);
            }
        } else {
            unsafe { DeleteCriticalSection(self.raw()) };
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
            *self.mutex.locked.get() = false;
            LeaveCriticalSection(self.mutex.raw());
        }
    }
}

impl<'a, T> MutexGuard<'a, T> {
    pub(super) fn mutex(&self) -> &'a Mutex<T> {
        self.mutex
    }
}
