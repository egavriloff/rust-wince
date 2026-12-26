use crate::ffi::OsString;
use crate::ffi::WideCStr;
use crate::path::{Path, PathBuf};
use core::mem::MaybeUninit;

use wince_sys::coredll::*;
use wince_sys::types::*;

use super::metadata::Metadata;
use super::path::wide_path;
use crate::io::{Error, ErrorKind, Result};

pub struct DirEntry {
    parent: PathBuf,
    name: OsString,
    metadata: Metadata,
}

impl DirEntry {
    pub fn file_type(&self) -> Result<super::FileType> {
        Ok(self.metadata.file_type())
    }
    /// Lossless native name. Use into_string for checked UTF-8 conversion.
    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }

    pub fn path(&self) -> PathBuf {
        self.parent.join(&self.name)
    }

    pub fn metadata(&self) -> Result<Metadata> {
        Ok(self.metadata.clone())
    }
}

pub struct ReadDir {
    handle: HANDLE,
    parent: PathBuf,
    first: Option<WIN32_FIND_DATAW>,
    finished: bool,
}

impl Iterator for ReadDir {
    type Item = Result<DirEntry>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }

        loop {
            let data = if let Some(data) = self.first.take() {
                data
            } else {
                let mut data = MaybeUninit::<WIN32_FIND_DATAW>::zeroed();

                // SAFETY: An unfinished iterator owns a live search handle, and
                // data has space for one writable WIN32_FIND_DATAW.
                let result = unsafe { FindNextFileW(self.handle, data.as_mut_ptr()) };

                if result == FALSE {
                    let error = Error::last_os_error();
                    self.finished = true;

                    if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                        return None;
                    }

                    return Some(Err(error));
                }

                // SAFETY: The record was zeroed and FindNextFileW succeeded.
                unsafe { data.assume_init() }
            };

            let Some(wide) = WideCStr::from_slice_until_nul(&data.cFileName) else {
                return Some(Err(ErrorKind::InvalidData.into()));
            };

            // A directory record must never replace or escape the parent.
            if wide.is_empty()
                || wide
                    .as_slice()
                    .iter()
                    .any(|&u| matches!(u, 47 | 92 | 42 | 63))
            {
                return Some(Err(ErrorKind::InvalidData.into()));
            }
            let name = OsString::from_wide(wide.as_slice());
            if name == "." || name == ".." {
                continue;
            }

            return Some(Ok(DirEntry {
                parent: self.parent.clone(),
                name,
                metadata: Metadata::from_find_data(&data),
            }));
        }
    }
}

impl Drop for ReadDir {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE {
            // SAFETY: This iterator owns the handle returned by FindFirstFileW.
            unsafe {
                FindClose(self.handle);
            }
        }
    }
}

/// Returns an iterator over a directory's entries, excluding `.` and `..`.
///
/// The path must identify a directory. An initial wildcard search with no
/// matches on Windows CE produces an empty iterator. Other search failures
/// are returned as errors, either here or when advancing the iterator.
pub fn read_dir<P: AsRef<Path>>(path: P) -> Result<ReadDir> {
    let path = path.as_ref();
    let wide = wide_path(path)?;

    // SAFETY: wide is NUL-terminated and lives through the call.
    let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };

    if attributes == INVALID_FILE_ATTRIBUTES {
        return Err(Error::last_os_error());
    }

    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ErrorKind::InvalidInput.into());
    }

    let pattern = super::path::search_pattern(path)?;
    let mut data = MaybeUninit::<WIN32_FIND_DATAW>::zeroed();

    // SAFETY: pattern is NUL-terminated, and data has space for one writable
    // WIN32_FIND_DATAW.
    let handle = unsafe { FindFirstFileW(pattern.as_ptr(), data.as_mut_ptr()) };

    if handle == INVALID_HANDLE_VALUE {
        let error = Error::last_os_error();

        // The parent passed the directory attribute check. On CE, a wildcard
        // search in an empty directory can return either no-match code here.
        if matches!(
            error.raw_os_error().map(|code| code as DWORD),
            Some(ERROR_FILE_NOT_FOUND | ERROR_NO_MORE_FILES)
        ) {
            return Ok(ReadDir {
                handle,
                parent: path.to_path_buf(),
                first: None,
                finished: true,
            });
        }

        return Err(error);
    }

    Ok(ReadDir {
        handle,
        parent: path.to_path_buf(),
        // SAFETY: The record was zeroed and FindFirstFileW returned a handle.
        first: Some(unsafe { data.assume_init() }),
        finished: false,
    })
}
