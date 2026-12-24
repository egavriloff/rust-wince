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

pub fn create_dir_all<P: AsRef<Path>>(path: P) -> Result<()> {
    use crate::path::{PathBuf, is_separator};

    let path = path.as_ref();
    let mut current = PathBuf::new();

    if path.is_absolute() {
        current.push("\\");
    }

    for component in path.as_str().split(is_separator) {
        if component.is_empty() || component == "." {
            continue;
        }

        current.push(component);

        match create_dir(&current) {
            Ok(()) => {}
            Err(error) => {
                let wide = wide_path(current.as_path())?;
                let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };

                if attributes == INVALID_FILE_ATTRIBUTES
                    || attributes & FILE_ATTRIBUTE_DIRECTORY == 0
                {
                    return Err(error);
                }
            }
        }
    }

    Ok(())
}

pub fn remove_dir_all<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = path.as_ref();

    if path.file_name().is_none() {
        return Err(crate::io::ErrorKind::InvalidInput.into());
    }

    for entry in super::read_dir(path)? {
        let entry = entry?;
        let metadata = entry.metadata()?;

        if metadata.is_dir() {
            remove_dir_all(entry.path())?;
        } else {
            remove_file(entry.path())?;
        }
    }

    remove_dir(path)
}
