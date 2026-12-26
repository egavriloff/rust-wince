use alloc::string::String;
use alloc::vec::Vec;
use core::mem::MaybeUninit;
use core::ptr;

use wince_sys::coredll::CloseHandle;
use wince_sys::process::{CreateProcessW, PROCESS_INFORMATION};
use wince_sys::types::{FALSE, INVALID_HANDLE_VALUE};

use crate::ffi::WideCString;
use crate::io::{Error, ErrorKind, Result};
use crate::path::{Path, PathBuf};

use super::{Child, ExitStatus, quoting};

pub struct Command {
    program: PathBuf,
    args: Vec<String>,
}

impl Command {
    pub fn new<P: AsRef<Path>>(program: P) -> Self {
        Self {
            program: program.as_ref().to_path_buf(),
            args: Vec::new(),
        }
    }

    pub fn arg<S: AsRef<str>>(&mut self, arg: S) -> &mut Self {
        self.args.push(String::from(arg.as_ref()));
        self
    }

    pub fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for arg in args {
            self.arg(arg);
        }

        self
    }

    pub fn spawn(&mut self) -> Result<Child> {
        let program = self.program.to_str().ok_or(ErrorKind::InvalidInput)?;

        if program.is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }

        let program = WideCString::new(program).ok_or(ErrorKind::InvalidInput)?;

        let mut command = String::new();

        for (index, arg) in self.args.iter().enumerate() {
            if index != 0 {
                command.push(' ');
            }

            quoting::quote(arg, &mut command);
        }

        let mut command = WideCString::new(&command)
            .ok_or(ErrorKind::InvalidInput)?
            .into_vec_with_nul();

        let mut info = MaybeUninit::<PROCESS_INFORMATION>::zeroed();

        // SAFETY: NUL-terminated inputs live through the synchronous call,
        // command storage is writable, and info has the CE output layout.
        let result = unsafe {
            CreateProcessW(
                program.as_ptr(),
                command.as_mut_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                FALSE,
                0,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                info.as_mut_ptr(),
            )
        };

        if result == FALSE {
            return Err(Error::last_os_error());
        }

        // SAFETY: successful creation initialized the output fields.
        let info = unsafe { info.assume_init() };

        if !info.hThread.is_null() && info.hThread != INVALID_HANDLE_VALUE {
            // SAFETY: release the returned primary-thread handle once.
            unsafe {
                CloseHandle(info.hThread);
            }
        }

        if info.hProcess.is_null() || info.hProcess == INVALID_HANDLE_VALUE {
            return Err(ErrorKind::InvalidData.into());
        }

        Ok(Child {
            handle: info.hProcess,
            id: info.dwProcessId,
        })
    }

    pub fn status(&mut self) -> Result<ExitStatus> {
        self.spawn()?.wait()
    }
}
