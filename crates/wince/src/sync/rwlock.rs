use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};

use super::{Condvar, Mutex};
use crate::io::{ErrorKind, Result};

struct State {
    readers: usize,
    waiting_writers: usize,
    writer: bool,
}

pub struct RwLock<T> {
    state: Mutex<State>,
    changed: Condvar,
    value: UnsafeCell<T>,
}

unsafe impl<T: Send> Send for RwLock<T> {}
unsafe impl<T: Send + Sync> Sync for RwLock<T> {}

impl<T> RwLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            state: Mutex::new(State {
                readers: 0,
                waiting_writers: 0,
                writer: false,
            }),
            changed: Condvar::new(),
            value: UnsafeCell::new(value),
        }
    }

    pub fn read(&self) -> Result<RwLockReadGuard<'_, T>> {
        let state = self.state.lock()?;

        let mut state = self
            .changed
            .wait_while(state, |s| s.writer || s.waiting_writers != 0)?;

        state.readers = state.readers.checked_add(1).expect("Reader count overflow");

        Ok(RwLockReadGuard {
            lock: self,
            marker: PhantomData,
        })
    }

    pub fn try_read(&self) -> Result<RwLockReadGuard<'_, T>> {
        let mut state = self.state.try_lock()?;

        if state.writer || state.waiting_writers != 0 {
            return Err(ErrorKind::WouldBlock.into());
        }

        state.readers = state.readers.checked_add(1).expect("Reader count overflow");

        Ok(RwLockReadGuard {
            lock: self,
            marker: PhantomData,
        })
    }

    pub fn write(&self) -> Result<RwLockWriteGuard<'_, T>> {
        let mut state = self.state.lock()?;

        state.waiting_writers = state
            .waiting_writers
            .checked_add(1)
            .expect("Writer count overflow");

        while state.writer || state.readers != 0 {
            state = match self.changed.wait(state) {
                Ok(state) => state,
                Err(error) => {
                    let mut state = self.state.lock().expect("Failed to recover lock state");

                    state.waiting_writers -= 1;

                    self.changed.notify_all().expect("Failed to notify waiters");

                    return Err(error);
                }
            };
        }

        state.waiting_writers -= 1;
        state.writer = true;

        Ok(RwLockWriteGuard {
            lock: self,
            marker: PhantomData,
        })
    }

    pub fn try_write(&self) -> Result<RwLockWriteGuard<'_, T>> {
        let mut state = self.state.try_lock()?;

        if state.writer || state.readers != 0 || state.waiting_writers != 0 {
            return Err(ErrorKind::WouldBlock.into());
        }

        state.writer = true;

        Ok(RwLockWriteGuard {
            lock: self,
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

pub struct RwLockReadGuard<'a, T> {
    lock: &'a RwLock<T>,
    marker: PhantomData<*mut ()>,
}

impl<T> Deref for RwLockReadGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> Drop for RwLockReadGuard<'_, T> {
    fn drop(&mut self) {
        let mut state = self.lock.state.lock().expect("Failed to lock reader state");

        state.readers -= 1;

        if state.readers == 0 {
            self.lock
                .changed
                .notify_all()
                .expect("Failed to notify waiters");
        }
    }
}

pub struct RwLockWriteGuard<'a, T> {
    lock: &'a RwLock<T>,
    marker: PhantomData<*mut ()>,
}

impl<T> Deref for RwLockWriteGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> DerefMut for RwLockWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for RwLockWriteGuard<'_, T> {
    fn drop(&mut self) {
        let mut state = self.lock.state.lock().expect("Failed to lock writer state");

        state.writer = false;

        self.lock
            .changed
            .notify_all()
            .expect("Failed to notify waiters");
    }
}

impl<T: Default> Default for RwLock<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}
impl<T> From<T> for RwLock<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

// Shared references to a guard expose only &T. Drop stays on the owning thread.
unsafe impl<T: Sync> Sync for RwLockReadGuard<'_, T> {}
unsafe impl<T: Sync> Sync for RwLockWriteGuard<'_, T> {}

impl<'a, T> RwLockWriteGuard<'a, T> {
    /// Transfer exclusive ownership to one reader without a writer gap.
    pub fn downgrade(s: Self) -> RwLockReadGuard<'a, T> {
        let lock = s.lock;
        let mut state = lock.state.lock().unwrap();
        state.writer = false;
        state.readers = 1;
        core::mem::forget(s);
        if state.waiting_writers == 0 {
            lock.changed.notify_all().unwrap();
        }
        RwLockReadGuard {
            lock,
            marker: PhantomData,
        }
    }
}
