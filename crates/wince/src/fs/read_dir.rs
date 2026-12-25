use crate::ffi::WideCStr;
use crate::path::{Path, PathBuf};
use alloc::string::String;
use core::mem::MaybeUninit;

use wince_sys::coredll::*;
use wince_sys::types::*;

use super::metadata::Metadata;
use super::path::wide_path;
use crate::io::{Error, ErrorKind, Result};

pub struct DirEntry {
    parent: PathBuf,
    name: String,
    metadata: Metadata,
}

impl DirEntry {
    pub fn file_name(&self) -> String {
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

                let result = unsafe { FindNextFileW(self.handle, data.as_mut_ptr()) };

                if result == FALSE {
                    let error = Error::last_os_error();
                    self.finished = true;

                    if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                        return None;
                    }

                    return Some(Err(error));
                }

                unsafe { data.assume_init() }
            };

            let Some(wide) = WideCStr::from_slice_until_nul(&data.cFileName) else {
                return Some(Err(ErrorKind::InvalidData.into()));
            };

            let name = match wide.to_string() {
                Ok(name) => name,
                Err(_) => {
                    return Some(Err(ErrorKind::InvalidData.into()));
                }
            };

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
            unsafe {
                FindClose(self.handle);
            }
        }
    }
}

pub fn read_dir<P: AsRef<Path>>(path: P) -> Result<ReadDir> {
    let path = path.as_ref();
    let wide = wide_path(path)?;

    let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };

    if attributes == INVALID_FILE_ATTRIBUTES {
        return Err(Error::last_os_error());
    }

    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ErrorKind::InvalidInput.into());
    }

    let pattern = path.join("*");
    let pattern = wide_path(pattern.as_path())?;
    let mut data = MaybeUninit::<WIN32_FIND_DATAW>::zeroed();

    let handle = unsafe { FindFirstFileW(pattern.as_ptr(), data.as_mut_ptr()) };

    if handle == INVALID_HANDLE_VALUE {
        let error = Error::last_os_error();

        if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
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
        first: Some(unsafe { data.assume_init() }),
        finished: false,
    })
}
