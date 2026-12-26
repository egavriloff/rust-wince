use wince_sys::coredll::CloseHandle;
use wince_sys::process::GetExitCodeProcess;
use wince_sys::thread::{INFINITE, WAIT_OBJECT_0, WAIT_TIMEOUT, WaitForSingleObject};
use wince_sys::types::{FALSE, HANDLE};

use crate::io::{Error, Result};

use super::ExitStatus;

pub struct Child {
    pub(super) handle: HANDLE,
    pub(super) id: u32,
}

impl Child {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn wait(&mut self) -> Result<ExitStatus> {
        match unsafe { WaitForSingleObject(self.handle, INFINITE) } {
            WAIT_OBJECT_0 => self.exit_status(),
            _ => Err(Error::last_os_error()),
        }
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        match unsafe { WaitForSingleObject(self.handle, 0) } {
            WAIT_OBJECT_0 => self.exit_status().map(Some),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(Error::last_os_error()),
        }
    }

    fn exit_status(&self) -> Result<ExitStatus> {
        let mut code = 0;

        if unsafe { GetExitCodeProcess(self.handle, &mut code) } == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(ExitStatus(code))
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
