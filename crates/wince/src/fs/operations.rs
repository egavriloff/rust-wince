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

pub fn create_dir(path: &str) -> Result<()> {
    let path = wide_path(path)?;

    check(unsafe { CreateDirectoryW(path.as_ptr(), ptr::null_mut()) })
}

pub fn remove_dir(path: &str) -> Result<()> {
    let path = wide_path(path)?;

    check(unsafe { RemoveDirectoryW(path.as_ptr()) })
}

pub fn remove_file(path: &str) -> Result<()> {
    let path = wide_path(path)?;

    check(unsafe { DeleteFileW(path.as_ptr()) })
}

pub fn rename(from: &str, to: &str) -> Result<()> {
    let from = wide_path(from)?;
    let to = wide_path(to)?;

    check(unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) })
}
