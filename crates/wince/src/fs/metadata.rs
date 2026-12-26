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
    created: Result<crate::time::SystemTime>,
    accessed: Result<crate::time::SystemTime>,
    modified: Result<crate::time::SystemTime>,
}

impl Metadata {
    pub(super) fn from_find_data(data: &WIN32_FIND_DATAW) -> Self {
        Self {
            attributes: data.dwFileAttributes,
            created: timestamp(data.ftCreationTime),
            accessed: timestamp(data.ftLastAccessTime),
            modified: timestamp(data.ftLastWriteTime),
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

    // SAFETY: literal terminated path and writable full CE search record.
    let handle = unsafe { FindFirstFileW(path.as_ptr(), data.as_mut_ptr()) };

    if handle == INVALID_HANDLE_VALUE {
        let error = Error::last_os_error();

        if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
            return Err(crate::io::ErrorKind::NotFound.into());
        }

        return Err(error);
    }

    // SAFETY: the successful call owns one search handle and populated
    // a zeroed scalar record whose contents outlive that handle.
    unsafe {
        FindClose(handle);
        Ok(Metadata::from_find_data(&data.assume_init()))
    }
}

use crate::io::ErrorKind;
use crate::time::SystemTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FileType {
    directory: bool,
}
impl FileType {
    pub fn is_dir(&self) -> bool {
        self.directory
    }
    pub fn is_file(&self) -> bool {
        !self.directory
    }
}

/// CE read-only attribute only. This does not describe ACLs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Permissions {
    readonly: bool,
}
impl Permissions {
    pub fn readonly(&self) -> bool {
        self.readonly
    }
    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly
    }
}

/// Read-modify-write the current attributes. Concurrent changes may be lost.
pub fn set_permissions<P: AsRef<Path>>(path: P, perm: Permissions) -> Result<()> {
    let path = wide_path(path.as_ref())?;
    // SAFETY: the terminated path lives through both synchronous calls.
    let attrs = unsafe { GetFileAttributesW(path.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err(Error::last_os_error());
    }
    let mut attrs = attrs & !(FILE_ATTRIBUTE_NORMAL | FILE_ATTRIBUTE_READONLY);
    if perm.readonly() {
        attrs |= FILE_ATTRIBUTE_READONLY
    }
    if attrs == 0 {
        attrs = FILE_ATTRIBUTE_NORMAL
    }
    // SAFETY: same live path, no output pointers.
    super::operations::check(unsafe { SetFileAttributesW(path.as_ptr(), attrs) })
}

/// Unspecified times are left unchanged. CE filesystems may round timestamps.
#[derive(Clone, Copy, Debug, Default)]
pub struct FileTimes {
    pub(super) accessed: Option<SystemTime>,
    pub(super) modified: Option<SystemTime>,
}
impl FileTimes {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_accessed(mut self, time: SystemTime) -> Self {
        self.accessed = Some(time);
        self
    }
    pub fn set_modified(mut self, time: SystemTime) -> Self {
        self.modified = Some(time);
        self
    }
}
/// Requires a writable existing file.
pub fn set_times<P: AsRef<Path>>(path: P, times: FileTimes) -> Result<()> {
    super::File::options()
        .write(true)
        .open(path)?
        .set_times(times)
}
fn timestamp(t: FILETIME) -> Result<SystemTime> {
    if t.dwHighDateTime == 0 && t.dwLowDateTime == 0 {
        return Err(ErrorKind::Unsupported.into());
    }
    Ok(SystemTime::from_filetime(t))
}
impl Metadata {
    pub(super) fn from_handle(data: &BY_HANDLE_FILE_INFORMATION) -> Self {
        Self {
            attributes: data.dwFileAttributes,
            size: ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64,
            created: timestamp(data.ftCreationTime),
            accessed: timestamp(data.ftLastAccessTime),
            modified: timestamp(data.ftLastWriteTime),
        }
    }
    pub fn file_type(&self) -> FileType {
        FileType {
            directory: self.is_dir(),
        }
    }
    pub fn permissions(&self) -> Permissions {
        Permissions {
            readonly: self.is_readonly(),
        }
    }
    pub fn created(&self) -> Result<SystemTime> {
        self.created
    }
    pub fn accessed(&self) -> Result<SystemTime> {
        self.accessed
    }
    pub fn modified(&self) -> Result<SystemTime> {
        self.modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{Duration, UNIX_EPOCH};
    #[test]
    fn filetime_limits() {
        let ft = UNIX_EPOCH.to_filetime().unwrap();
        assert_eq!(
            (ft.dwHighDateTime, ft.dwLowDateTime),
            (0x019db1de, 0xd53e8000)
        );
        assert_eq!(timestamp(ft).unwrap(), UNIX_EPOCH);
        assert_eq!(
            timestamp(
                (UNIX_EPOCH + Duration::from_nanos(199))
                    .to_filetime()
                    .unwrap()
            )
            .unwrap(),
            UNIX_EPOCH + Duration::from_nanos(100)
        );
        assert!(
            timestamp(FILETIME {
                dwHighDateTime: 0,
                dwLowDateTime: 0
            })
            .is_err()
        );
        assert!(
            (UNIX_EPOCH + Duration::from_secs(2_000_000_000_000))
                .to_filetime()
                .is_err()
        );
    }
}
