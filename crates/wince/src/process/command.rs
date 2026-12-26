use crate::ffi::{OsStr, OsString};
use alloc::vec::Vec;
use core::mem::MaybeUninit;
use core::ptr;

use wince_sys::coredll::CloseHandle;
use wince_sys::process::{CreateProcessW, PROCESS_INFORMATION};
use wince_sys::types::{FALSE, INVALID_HANDLE_VALUE};

use crate::ffi::WideCString;
use crate::io::{Error, ErrorKind, Result};

use super::{Child, ExitStatus, quoting};

pub type CommandArgs<'a> =
    core::iter::Map<core::slice::Iter<'a, OsString>, fn(&OsString) -> &OsStr>;

/// CE passes a separate executable and writable command tail. Each argument
/// is quoted for Windows backslash/quote parsing, without shell expansion.
/// Embedded NULs and an empty program are rejected at spawn.
#[derive(Debug)]
pub struct Command {
    program: OsString,
    args: Vec<OsString>,
}

impl Command {
    pub fn new<P: AsRef<OsStr>>(program: P) -> Self {
        Self {
            program: program.as_ref().to_os_string(),
            args: Vec::new(),
        }
    }

    pub fn arg<S: AsRef<OsStr>>(&mut self, arg: S) -> &mut Self {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        for arg in args {
            self.arg(arg);
        }

        self
    }

    pub fn get_program(&self) -> &OsStr {
        &self.program
    }
    pub fn get_args(&self) -> CommandArgs<'_> {
        self.args.iter().map(OsString::as_os_str)
    }

    fn inputs(&self) -> Result<(WideCString, Vec<u16>)> {
        if self.program.is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let program = WideCString::from_vec(self.program.encode_wide().collect())
            .ok_or(ErrorKind::InvalidInput)?;
        let mut command = Vec::new();
        for (index, arg) in self.get_args().enumerate() {
            if index != 0 {
                command.push(32)
            }
            quoting::quote(arg, &mut command);
        }
        let command = WideCString::from_vec(command)
            .ok_or(ErrorKind::InvalidInput)?
            .into_vec_with_nul();
        Ok((program, command))
    }

    pub fn spawn(&mut self) -> Result<Child> {
        let (program, mut command) = self.inputs()?;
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

        let mut thread_error = None;
        if !info.hThread.is_null() && info.hThread != INVALID_HANDLE_VALUE {
            // SAFETY: release the returned primary-thread handle once.
            if unsafe { CloseHandle(info.hThread) } == FALSE {
                thread_error = Some(Error::last_os_error());
            }
        }

        if info.hProcess.is_null() || info.hProcess == INVALID_HANDLE_VALUE {
            return Err(ErrorKind::InvalidData.into());
        }

        Ok(Child {
            handle: info.hProcess,
            id: info.dwProcessId,
            status: None,
            thread_error,
        })
    }

    /// Wait indefinitely. For finite budgets use spawn and Child::wait_timeout.
    pub fn status(&mut self) -> Result<ExitStatus> {
        let mut child = self.spawn()?;
        let status = child.wait()?;
        child.close()?;
        Ok(status)
    }
}

#[test]
fn wide_inputs() {
    let program = OsString::from_wide(&[92, 0xd800]);
    let mut cmd = Command::new(&program);
    cmd.args(["", "a b", "a\t", "😀"]);
    for n in 0..10 {
        let mut units = vec![0xd800];
        units.extend(core::iter::repeat_n(92, n));
        units.extend([34, 0xdc00]);
        units.extend(core::iter::repeat_n(92, n));
        cmd.arg(OsString::from_wide(&units));
    }
    let (path, tail) = cmd.inputs().unwrap();
    assert_eq!(path.as_slice_with_nul(), [92, 0xd800, 0]);
    assert_eq!(tail.last(), Some(&0));
    let parsed = crate::env::args::parse(&tail[..tail.len() - 1]);
    assert!(
        parsed
            .iter()
            .map(|v| OsString::from_wide(v))
            .eq(cmd.get_args().map(OsStr::to_os_string))
    );
    for name in ["", "a\0b"] {
        assert_eq!(
            Command::new(name).inputs().unwrap_err().kind(),
            ErrorKind::InvalidInput
        )
    }
    assert_eq!(
        cmd.arg(OsString::from_wide(&[0xd800, 0]))
            .inputs()
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
}
