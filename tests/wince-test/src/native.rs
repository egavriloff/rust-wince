//! Bootstrap independent of wince::{env,fs,process,time}.
use crate::protocol::{self, KILLED, MAX_RECORD, Process};
use alloc::{format, string::String, vec::Vec};
use core::{mem, ptr};
use wince_sys::{coredll::*, env::*, process::*, thread::*, types::*};

pub type Os<T> = Result<T, u32>;

fn check(ok: BOOL) -> Os<()> {
    if ok == FALSE { Err(last()) } else { Ok(()) }
}

fn last() -> u32 {
    // SAFETY: reads only the current thread's error slot.
    unsafe { GetLastError() }
}

pub fn tick() -> u32 {
    // SAFETY: no parameters or borrowed storage.
    unsafe { GetTickCount() }
}

pub fn platform() -> Os<String> {
    // SAFETY: integer-only C layout, entire output initialized, size set per CE.
    let mut info: OSVERSIONINFOW = unsafe { mem::zeroed() };
    info.dwOSVersionInfoSize = mem::size_of_val(&info) as u32;
    check(unsafe { GetVersionExW(&mut info) })?;
    Ok(format!(
        "CE {}.{}.{} platform {}",
        info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber, info.dwPlatformId
    ))
}

pub fn executable() -> Os<String> {
    let mut buf = [0; MAX_PATH];
    // SAFETY: null selects this image, buffer size is in WCHARs.
    let n =
        unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), MAX_PATH as u32) } as usize;
    if n == 0 {
        return Err(last());
    }
    if n >= MAX_PATH || buf[n] != 0 || buf[..n].contains(&0) || buf[0] != 92 {
        return Err(ERROR_INVALID_PARAMETER);
    }
    String::from_utf16(&buf[..n]).map_err(|_| ERROR_INVALID_PARAMETER)
}

pub fn command() -> Option<String> {
    String::from_utf16(command_units()?).ok()
}

pub fn command_units() -> Option<&'static [u16]> {
    // SAFETY: CE owns the terminated command line for the process lifetime.
    // No thread mutates it. Reject excessive input before parsing child mode.
    unsafe {
        let p = GetCommandLineW();
        if p.is_null() {
            return None;
        }
        let len = (0..1024).find(|&n| *p.add(n) == 0)?;
        Some(core::slice::from_raw_parts(p, len))
    }
}

fn wide(text: &str) -> Os<Vec<u16>> {
    let v: Vec<_> = text.encode_utf16().chain([0]).collect();
    if v.len() > MAX_PATH || text.contains('\0') {
        Err(ERROR_INVALID_PARAMETER)
    } else {
        Ok(v)
    }
}

pub fn create_dir(path: &str) -> Os<()> {
    let name = wide(path)?;
    // SAFETY: terminated input lives across call, default security.
    check(unsafe { CreateDirectoryW(name.as_ptr(), ptr::null_mut()) })
}

pub fn remove_file(path: &str) -> Os<()> {
    let name = wide(path)?;
    // SAFETY: name is terminated, within MAX_PATH, and lives across call.
    check(unsafe { DeleteFileW(name.as_ptr()) })
}

pub struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: sole owner on early return. Never retries a failed close.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

impl Owned {
    pub fn close(self) -> Os<()> {
        let handle = self.into_raw();
        // SAFETY: ownership consumed exactly once, including on failure.
        check(unsafe { CloseHandle(handle) })
    }
    pub fn into_raw(self) -> HANDLE {
        let h = self.0;
        mem::forget(self);
        h
    }
    /// SAFETY: transfer a valid exclusive file handle, once.
    pub unsafe fn from_raw(h: HANDLE) -> Self {
        Self(h)
    }

    fn open(path: &str, access: u32, disposition: u32) -> Os<Self> {
        let name = wide(path)?;
        // SAFETY: live terminated name, no sharing, synchronous file.
        let h = unsafe {
            CreateFileW(
                name.as_ptr(),
                access,
                0,
                ptr::null_mut(),
                disposition,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            Err(last())
        } else if h.is_null() {
            Err(ERROR_INVALID_HANDLE)
        } else {
            Ok(Self(h))
        }
    }
    pub fn create(path: &str) -> Os<Self> {
        Self::open(path, GENERIC_WRITE, CREATE_NEW)
    }
    pub fn event(&mut self, bytes: &[u8]) -> Os<()> {
        // SAFETY: synchronous calls borrow the live handle and input only for
        // the duration of the call. write_event validates the returned count.
        protocol::write_event(
            bytes,
            |b| {
                let mut n = 0;
                check(unsafe {
                    WriteFile(
                        self.0,
                        b.as_ptr().cast(),
                        b.len() as u32,
                        &mut n,
                        ptr::null_mut(),
                    )
                })?;
                Ok(n as usize)
            },
            || check(unsafe { FlushFileBuffers(self.0) }),
        )
    }

    pub fn read(path: &str) -> Os<Vec<u8>> {
        let file = match Self::open(path, GENERIC_READ, OPEN_EXISTING) {
            Err(ERROR_FILE_NOT_FOUND) => return Ok(Vec::new()),
            other => other?,
        };
        // One extra byte detects oversized records even at a valid prefix.
        let mut data = alloc::vec![0; MAX_RECORD+1];
        let mut offset = 0;
        while offset < data.len() {
            let buf = &mut data[offset..];
            let mut n = 0;
            // SAFETY: synchronous write into the remaining initialized extent.
            match check(unsafe {
                ReadFile(
                    file.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut n,
                    ptr::null_mut(),
                )
            }) {
                Err(ERROR_HANDLE_EOF) => break,
                other => other?,
            }
            if n == 0 {
                break;
            }
            if n as usize > buf.len() {
                return Err(ERROR_INVALID_PARAMETER);
            }
            offset += n as usize;
        }
        file.close()?;
        data.truncate(offset);
        Ok(data)
    }
}

pub struct Child {
    process: Owned,
}
pub struct Spawn {
    pub child: Option<Child>,
    pub thread_error: Option<u32>,
    pub pid: u32,
}

pub fn spawn(exe: &str, command: &str) -> Os<Spawn> {
    let exe = wide(exe)?;
    let mut args = wide(command)?;
    // SAFETY: process/thread handles and IDs admit zero. Inputs are live
    // through CreateProcessW, including the separately writable command.
    let mut info: PROCESS_INFORMATION = unsafe { mem::zeroed() };
    check(unsafe {
        CreateProcessW(
            exe.as_ptr(),
            args.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            FALSE,
            0,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            &mut info,
        )
    })?;
    let thread_error = if info.hThread.is_null() {
        None
    } else if info.hThread == INVALID_HANDLE_VALUE {
        Some(ERROR_INVALID_HANDLE)
    } else {
        Owned(info.hThread).close().err()
    };
    let child = if info.hProcess.is_null() || info.hProcess == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(Child {
            process: Owned(info.hProcess),
        })
    };
    Ok(Spawn {
        child,
        thread_error,
        pid: info.dwProcessId,
    })
}

impl Child {
    pub fn close(self) -> Os<()> {
        self.process.close()
    }
}

// All calls borrow our own process handle until the explicit close. Status
// output is initialized and consumed only after a successful signalled wait.
impl Process for Child {
    fn wait(&self, ms: u32) -> Os<bool> {
        match unsafe { WaitForSingleObject(self.process.0, ms) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            WAIT_FAILED => Err(last()),
            _ => Err(ERROR_INVALID_PARAMETER),
        }
    }
    fn terminate(&self) -> Os<()> {
        check(unsafe { TerminateProcess(self.process.0, KILLED) })
    }
    fn exit(&self) -> Os<u32> {
        let mut code = 0;
        check(unsafe { GetExitCodeProcess(self.process.0, &mut code) })?;
        Ok(code)
    }
}

/// Prevent accidental recursive supervision if a ROM loses the child command.
pub fn supervisor_guard() -> Os<Owned> {
    let name = wide("rust-wince-test-supervisor-v1")?;
    // SAFETY: CE borrows the name only through CreateEventW. On success we
    // own a handle even if the kernel returned an existing named event.
    unsafe {
        SetLastError(0);
        let handle = wince_sys::sync::CreateEventW(ptr::null_mut(), TRUE, FALSE, name.as_ptr());
        let error = GetLastError();
        if handle.is_null() {
            return Err(error);
        }
        let guard = Owned(handle);
        if error == ERROR_ALREADY_EXISTS {
            return Err(error);
        }
        Ok(guard)
    }
}
