use core::time::Duration;
use wince_sys::coredll::CloseHandle;
use wince_sys::process::{GetExitCodeProcess, TerminateProcess};
use wince_sys::thread::{INFINITE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WaitForSingleObject};
use wince_sys::types::{FALSE, HANDLE};

use crate::io::{Error, ErrorKind, Result};

use super::ExitStatus;

/// Owns the CE process handle. Dropping detaches without waiting or killing.
/// A signaled exit is cached, including nonzero and high-bit DWORD values.
#[derive(Debug)]
pub struct Child {
    pub(super) handle: HANDLE,
    pub(super) id: u32,
    pub(super) status: Option<ExitStatus>,
    pub(super) thread_error: Option<Error>,
}

impl Child {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn wait(&mut self) -> Result<ExitStatus> {
        self.wait_ms(INFINITE)?.ok_or(ErrorKind::Other.into())
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        self.wait_ms(0)
    }

    /// CE extension. Round up to milliseconds, returning None on timeout.
    /// Reject budgets beyond 0xffff_fffe ms to avoid an accidental infinite wait.
    pub fn wait_timeout(&mut self, timeout: Duration) -> Result<Option<ExitStatus>> {
        let ms = timeout.as_nanos().div_ceil(1_000_000);
        if ms >= INFINITE as u128 {
            return Err(ErrorKind::InvalidInput.into());
        }
        self.wait_ms(ms as u32)
    }

    /// Request termination with exit code 1. Already exited is success.
    /// Follow with wait_timeout to confirm termination. Drop only closes the handle.
    pub fn kill(&mut self) -> Result<()> {
        // SAFETY: this Child retains the owned process handle across the race.
        if self.try_wait()?.is_some() || unsafe { TerminateProcess(self.handle, 1) } != FALSE {
            return Ok(());
        }
        let error = Error::last_os_error();
        match self.try_wait() {
            Ok(Some(_)) => Ok(()),
            _ => Err(error),
        }
    }

    fn wait_ms(&mut self, ms: u32) -> Result<Option<ExitStatus>> {
        if let Some(status) = self.status {
            return Ok(Some(status));
        }
        // SAFETY: the handle is owned until Drop, and the wait borrows it.
        match unsafe { WaitForSingleObject(self.handle, ms) } {
            WAIT_OBJECT_0 => {
                let status = self.exit_status()?;
                self.status = Some(status);
                Ok(Some(status))
            }
            WAIT_TIMEOUT => Ok(None),
            WAIT_FAILED => Err(Error::last_os_error()),
            _ => Err(ErrorKind::Other.into()),
        }
    }

    fn exit_status(&self) -> Result<ExitStatus> {
        let mut code = 0;

        // SAFETY: owned process and a writable DWORD, used only on success.
        if unsafe { GetExitCodeProcess(self.handle, &mut code) } == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(ExitStatus(code))
    }
    /// CE extension. Detach and report handle cleanup failures, including
    /// any primary-thread close error deferred so spawn can return the child.
    /// No termination or wait is implied. Failed closes are never retried.
    pub fn close(mut self) -> Result<()> {
        self.release()
    }

    fn release(&mut self) -> Result<()> {
        let handle = core::mem::replace(&mut self.handle, core::ptr::null_mut());
        // SAFETY: only spawn supplies a non-null owned handle. Taking it
        // before closing prevents a second close in Drop.
        if !handle.is_null() && unsafe { CloseHandle(handle) } == FALSE {
            return Err(Error::last_os_error());
        }
        match self.thread_error.take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
