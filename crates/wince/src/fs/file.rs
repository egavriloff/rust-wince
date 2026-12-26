use super::path::wide_path;
use crate::path::Path;
use alloc::rc::Rc;
use core::ptr;

use wince_sys::coredll::*;
use wince_sys::types::*;

use super::OpenOptions;
use crate::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};

#[derive(Debug)]
pub struct File {
    handle: Rc<FileHandle>,
    append: bool,
}

#[derive(Debug)]
struct FileHandle(HANDLE);

impl Drop for FileHandle {
    fn drop(&mut self) {
        // SAFETY: this is the last owner of a successful CreateFileW result.
        unsafe { CloseHandle(self.0) };
    }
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
        share: DWORD,
    ) -> Result<Self> {
        let path = wide_path(path)?;

        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                share,
                ptr::null_mut(),
                disposition,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };

        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }

        Ok(Self {
            handle: Rc::new(FileHandle(handle)),
            append,
        })
    }

    /// Request FlushFileBuffers and propagate the native error on failure.
    /// Flush any BufWriter first. File::flush alone does not sync storage.
    pub fn sync_all(&self) -> Result<()> {
        let result = unsafe { FlushFileBuffers(self.handle.0) };

        if result == FALSE {
            return Err(Error::last_os_error());
        }

        Ok(())
    }
}

impl Read for &File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        let mut bytes_read = 0;

        let result = unsafe {
            ReadFile(
                self.handle.0,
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

        if bytes_read as usize > buf.len() {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(bytes_read as usize)
    }
}

impl Write for &File {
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
                self.handle.0,
                buf.as_ptr().cast(),
                buf.len().min(DWORD::MAX as usize) as DWORD,
                &mut bytes_written,
                ptr::null_mut(),
            )
        };

        if result == FALSE {
            return Err(Error::last_os_error());
        }

        if bytes_written as usize > buf.len() {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(bytes_written as usize)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Seek for &File {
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

            SetFilePointer(self.handle.0, offset as i32, &mut high, method)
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

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (&*self).read(buf)
    }
}
impl Write for File {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&*self).write(buf)
    }
    fn flush(&mut self) -> Result<()> {
        (&*self).flush()
    }
}
impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        (&*self).seek(pos)
    }
}

impl File {
    /// Atomically create a new read/write file, failing if it already exists.
    pub fn create_new<P: AsRef<Path>>(path: P) -> Result<Self> {
        Self::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
    }
    /// CE exposes a single flush operation for both data and metadata.
    pub fn sync_data(&self) -> Result<()> {
        self.sync_all()
    }

    /// Resize at a temporary file position. Serialize use of duplicates during
    /// this operation. A restoration error after a successful resize is returned
    /// even though the length has already changed. CE controls gap contents.
    pub fn set_len(&self, size: u64) -> Result<()> {
        if size > i64::MAX as u64 {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut file = self;
        let saved = file.stream_position()?;
        file.seek(SeekFrom::Start(size))?;
        // SAFETY: this live handle remains borrowed through the synchronous call.
        let result = super::operations::check(unsafe { SetEndOfFile(self.handle.0) });
        let restored = file.seek(SeekFrom::Start(saved));
        result.and(restored.map(|_| ()))
    }

    /// Share the open file and its current position with another File.
    /// CE 5.2 can reject native file handle duplication. Both wrappers
    /// retain the original handle, which closes when the last owner drops.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(Self {
            handle: Rc::clone(&self.handle),
            append: self.append,
        })
    }

    pub fn metadata(&self) -> Result<super::Metadata> {
        let mut info = core::mem::MaybeUninit::zeroed();
        // SAFETY: a full CE record with scalar fields is zeroed, written
        // synchronously and read only on success.
        unsafe {
            super::operations::check(GetFileInformationByHandle(self.handle.0, info.as_mut_ptr()))?;
            Ok(super::Metadata::from_handle(&info.assume_init()))
        }
    }

    /// FILETIME precision is 100 ns. Zero and all-ones sentinel values are rejected.
    pub fn set_times(&self, times: super::FileTimes) -> Result<()> {
        let accessed = times.accessed.map(|t| t.to_filetime()).transpose()?;
        let modified = times.modified.map(|t| t.to_filetime()).transpose()?;
        // SAFETY: optional initialized FILETIMEs outlive the call. Null
        // requests no change to the corresponding timestamp.
        super::operations::check(unsafe {
            SetFileTime(
                self.handle.0,
                ptr::null(),
                accessed.as_ref().map_or(ptr::null(), ptr::from_ref),
                modified.as_ref().map_or(ptr::null(), ptr::from_ref),
            )
        })
    }
    pub fn set_modified(&self, time: crate::time::SystemTime) -> Result<()> {
        self.set_times(super::FileTimes::new().set_modified(time))
    }
}
