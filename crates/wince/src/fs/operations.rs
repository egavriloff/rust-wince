use crate::path::Path;
use core::ptr;

use wince_sys::coredll::*;
use wince_sys::types::{BOOL, FALSE};

use super::path::wide_path;
use crate::io::{Error, Result};

pub(super) fn check(result: BOOL) -> Result<()> {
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
    use crate::path::{Component, PathBuf};
    let path = path.as_ref();
    if path.is_empty() {
        return Ok(());
    }
    wide_path(path)?;
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        if !matches!(component, Component::Normal(_)) {
            continue;
        }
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

/// Removes a private tree in postorder. Rejects roots and parent traversal.
/// Changes are not rolled back on failure. Do not race directory replacement.
pub fn remove_dir_all<P: AsRef<Path>>(path: P) -> Result<()> {
    let path = path.as_ref();

    if path.file_name_os().is_none()
        || path
            .components()
            .any(|c| matches!(c, crate::path::Component::ParentDir))
    {
        return Err(crate::io::ErrorKind::InvalidInput.into());
    }

    // Keep CE search records on the heap instead of growing the thread
    // stack by at least one WIN32_FIND_DATAW per level.
    let mut stack = alloc::vec![(path.to_path_buf(), super::read_dir(path)?)];
    while let Some((_, entries)) = stack.last_mut() {
        if let Some(entry) = entries.next() {
            let entry = entry?;
            let child = entry.path();
            if entry.file_type()?.is_dir() {
                let children = super::read_dir(&child)?;
                stack.push((child, children));
            } else {
                remove_file(child)?;
            }
        } else {
            let (dir, entries) = stack.pop().unwrap();
            drop(entries);
            remove_dir(dir)?;
        }
    }
    Ok(())
}

#[derive(Default, Debug)]
pub struct DirBuilder {
    recursive: bool,
}
impl DirBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn recursive(&mut self, recursive: bool) -> &mut Self {
        self.recursive = recursive;
        self
    }
    pub fn create<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        if self.recursive {
            create_dir_all(path)
        } else {
            create_dir(path)
        }
    }
}
pub fn exists<P: AsRef<Path>>(path: P) -> Result<bool> {
    path.as_ref().try_exists()
}
