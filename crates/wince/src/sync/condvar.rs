use crate::time::{Duration, Instant};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ptr::null_mut;

use super::{Mutex, MutexGuard};
use crate::io::{Error, ErrorKind, Result};

use wince_sys::coredll::CloseHandle;
use wince_sys::sync::{CreateEventW, SetEvent};
use wince_sys::thread::*;
use wince_sys::types::*;

struct Event(HANDLE);

unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Result<Self> {
        let handle = unsafe { CreateEventW(null_mut(), FALSE, FALSE, core::ptr::null()) };

        if handle.is_null() {
            return Err(Error::last_os_error());
        }

        Ok(Self(handle))
    }

    fn signal(&self) -> Result<()> {
        if unsafe { SetEvent(self.0) } == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(())
    }

    fn wait(&self) -> Result<()> {
        match unsafe { WaitForSingleObject(self.0, INFINITE) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_FAILED => Err(Error::last_os_error()),
            _ => Err(ErrorKind::Other.into()),
        }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Each waiter queues a private auto-reset event before releasing its guard.
/// Notifications are not buffered. A notification that removes the waiter
/// before timeout cleanup wins even if the native wait already timed out.
/// Always recheck the predicate under the mutex. Errors can consume the guard.
pub struct Condvar {
    waiters: Mutex<Vec<Arc<Event>>>,
}

impl Condvar {
    pub const fn new() -> Self {
        Self {
            waiters: Mutex::new(Vec::new()),
        }
    }

    pub fn wait<'a, T>(&self, guard: MutexGuard<'a, T>) -> Result<MutexGuard<'a, T>> {
        let event = Arc::new(Event::new()?);
        let mutex = guard.mutex();

        self.waiters.lock()?.push(Arc::clone(&event));

        drop(guard);

        let result = event.wait();

        self.waiters
            .lock()?
            .retain(|item| !Arc::ptr_eq(item, &event));

        let guard = mutex.lock()?;

        result?;

        Ok(guard)
    }

    pub fn notify_one(&self) -> Result<()> {
        let mut waiters = self.waiters.lock()?;

        if let Some(event) = waiters.first() {
            event.signal()?;
            waiters.remove(0);
        }

        Ok(())
    }

    pub fn notify_all(&self) -> Result<()> {
        let mut waiters = self.waiters.lock()?;

        while let Some(event) = waiters.last() {
            event.signal()?;
            waiters.pop();
        }

        Ok(())
    }
}

impl Default for Condvar {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitTimeoutResult(bool);

impl WaitTimeoutResult {
    pub fn timed_out(&self) -> bool {
        self.0
    }
}

impl Condvar {
    pub fn wait_while<'a, T, F>(
        &self,
        mut guard: MutexGuard<'a, T>,
        mut condition: F,
    ) -> Result<MutexGuard<'a, T>>
    where
        F: FnMut(&mut T) -> bool,
    {
        while condition(&mut *guard) {
            guard = self.wait(guard)?;
        }

        Ok(guard)
    }

    pub fn wait_timeout<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        duration: Duration,
    ) -> Result<(MutexGuard<'a, T>, WaitTimeoutResult)> {
        let event = Arc::new(Event::new()?);
        let mutex = guard.mutex();

        self.waiters.lock()?.push(Arc::clone(&event));

        drop(guard);

        let start = Instant::now();

        let result = loop {
            let remaining = duration.saturating_sub(start.elapsed());

            let millis = remaining
                .as_nanos()
                .div_ceil(1_000_000)
                .min((INFINITE - 1) as u128) as u32;

            match unsafe { WaitForSingleObject(event.0, millis) } {
                WAIT_OBJECT_0 => break Ok(false),
                WAIT_TIMEOUT => {
                    if start.elapsed() >= duration {
                        break Ok(true);
                    }
                }
                WAIT_FAILED => {
                    break Err(Error::last_os_error());
                }
                _ => break Err(ErrorKind::Other.into()),
            }
        };

        let mut waiters = self.waiters.lock()?;

        let queued = waiters.iter().any(|item| Arc::ptr_eq(item, &event));

        waiters.retain(|item| !Arc::ptr_eq(item, &event));

        drop(waiters);

        let guard = mutex.lock()?;
        let timed_out = result? && queued;

        Ok((guard, WaitTimeoutResult(timed_out)))
    }

    pub fn wait_timeout_while<'a, T, F>(
        &self,
        mut guard: MutexGuard<'a, T>,
        duration: Duration,
        mut condition: F,
    ) -> Result<(MutexGuard<'a, T>, WaitTimeoutResult)>
    where
        F: FnMut(&mut T) -> bool,
    {
        let start = Instant::now();

        while condition(&mut *guard) {
            let remaining = duration.saturating_sub(start.elapsed());

            if remaining.is_zero() {
                return Ok((guard, WaitTimeoutResult(true)));
            }

            let (next, _) = self.wait_timeout(guard, remaining)?;

            guard = next;
        }

        Ok((guard, WaitTimeoutResult(false)))
    }
}
