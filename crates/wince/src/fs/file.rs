use super::path::wide_path;
use crate::path::Path;
use core::ptr;

use wince_sys::coredll::*;
use wince_sys::types::*;

use super::OpenOptions;
use crate::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};

pub struct File {
    handle: HANDLE,
    append: bool,
}

impl File {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        OpenOptions::new().read(true).open(path)
    }

    pub fn create<P: AsRef<Path>>(path: P) -> Result<Self> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
    }

    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    pub(super) fn open_inner(
        path: &Path,
        access: DWORD,
        disposition: DWORD,
        append: bool,
    ) -> Result<Self> {
        let path = wide_path(path)?;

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

        Ok(Self { handle, append })
    }

    /// Request FlushFileBuffers and propagate the native error on failure.
    /// Flush any BufWriter first. File::flush alone does not sync storage.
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

        if self.append {
            self.seek(SeekFrom::End(0))?;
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

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let (offset, method) = match pos {
            SeekFrom::Start(offset) => {
                let offset =
                    i64::try_from(offset).map_err(|_| Error::from(ErrorKind::InvalidInput))?;

                (offset, FILE_BEGIN)
            }
            SeekFrom::Current(offset) => (offset, FILE_CURRENT),
            SeekFrom::End(offset) => (offset, FILE_END),
        };

        let mut high = (offset >> 32) as i32;

        let low = unsafe {
            SetLastError(ERROR_SUCCESS);

            SetFilePointer(self.handle, offset as i32, &mut high, method)
        };

        if low == INVALID_SET_FILE_POINTER {
            let error = unsafe { GetLastError() };

            if error != ERROR_SUCCESS {
                return Err(Error::from_raw_os_error(error as i32));
            }
        }

        Ok(((high as u32 as u64) << 32) | low as u64)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
