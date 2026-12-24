use alloc::vec::Vec;
use core::ptr;

use wince_sys::coredll::*;
use wince_sys::types::*;

use crate::io::{Error, ErrorKind, Read, Result, Write};

pub struct File {
    handle: HANDLE,
}

impl File {
    pub fn open(path: &str) -> Result<Self> {
        Self::open_inner(path, GENERIC_READ, OPEN_EXISTING)
    }

    pub fn create(path: &str) -> Result<Self> {
        Self::open_inner(path, GENERIC_WRITE, CREATE_ALWAYS)
    }

    fn open_inner(path: &str, access: DWORD, disposition: DWORD) -> Result<Self> {
        if path.is_empty() || path.contains('\0') {
            return Err(ErrorKind::InvalidInput.into());
        }

        let path: Vec<u16> = path.encode_utf16().chain(core::iter::once(0)).collect();

        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                disposition,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };

        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }

        Ok(Self { handle })
    }

    pub fn sync_all(&self) -> Result<()> {
        let result = unsafe { FlushFileBuffers(self.handle) };

        if result == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(())
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        let mut bytes_read = 0;

        let result = unsafe {
            ReadFile(
                self.handle,
                buf.as_mut_ptr().cast(),
                buf.len().min(DWORD::MAX as usize) as DWORD,
                &mut bytes_read,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            let error = Error::last_os_error();

            if error.raw_os_error() == Some(ERROR_HANDLE_EOF as i32) {
                return Ok(0);
            }

            return Err(error);
        }

        Ok(bytes_read as usize)
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        let mut bytes_written = 0;

        let result = unsafe {
            WriteFile(
                self.handle,
                buf.as_ptr().cast(),
                buf.len().min(DWORD::MAX as usize) as DWORD,
                &mut bytes_written,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(bytes_written as usize)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
