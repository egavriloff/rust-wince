use crate::path::Path;
use core::mem::MaybeUninit;

use wince_sys::coredll::*;
use wince_sys::types::*;

use super::path::wide_path;
use crate::io::{Error, Result};

#[derive(Clone, Debug)]
pub struct Metadata {
    attributes: DWORD,
    size: u64,
}

impl Metadata {
    pub(super) fn from_find_data(data: &WIN32_FIND_DATAW) -> Self {
        Self {
            attributes: data.dwFileAttributes,
            size: ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64,
        }
    }

    pub fn len(&self) -> u64 {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    pub fn is_dir(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }

    pub fn is_file(&self) -> bool {
        !self.is_dir()
    }

    pub fn is_readonly(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_READONLY != 0
    }
}

pub fn metadata<P: AsRef<Path>>(path: P) -> Result<Metadata> {
    let path = wide_path(path.as_ref())?;
    let mut data = MaybeUninit::<WIN32_FIND_DATAW>::zeroed();

    let handle = unsafe { FindFirstFileW(path.as_ptr(), data.as_mut_ptr()) };

    if handle == INVALID_HANDLE_VALUE {
        let error = Error::last_os_error();

        if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
            return Err(crate::io::ErrorKind::NotFound.into());
        }

        return Err(error);
    }

    unsafe {
        FindClose(handle);
        Ok(Metadata::from_find_data(&data.assume_init()))
    }
}
