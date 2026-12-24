use crate::path::Path;
use core::ptr;

use wince_sys::coredll::*;
use wince_sys::types::{BOOL, FALSE};

use super::path::wide_path;
use crate::io::{Error, Result};

fn check(result: BOOL) -> Result<()> {
    if result == FALSE {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

pub fn create_dir<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = wide_path(path.as_ref())?;

    check(unsafe { CreateDirectoryW(path.as_ptr(), ptr::null_mut()) })
}

pub fn remove_dir<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = wide_path(path.as_ref())?;

    check(unsafe { RemoveDirectoryW(path.as_ptr()) })
}

pub fn remove_file<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = wide_path(path.as_ref())?;

    check(unsafe { DeleteFileW(path.as_ptr()) })
}

pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> Result<()> {
    let from = wide_path(from.as_ref())?;
    let to = wide_path(to.as_ref())?;

    check(unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) })
}

pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> Result<u64> {
    let from = wide_path(from.as_ref())?;
    let to = to.as_ref();
    let wide_to = wide_path(to)?;

    check(unsafe { CopyFileW(from.as_ptr(), wide_to.as_ptr(), FALSE) })?;

    Ok(super::metadata(to)?.len())
}
