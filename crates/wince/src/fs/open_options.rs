use crate::path::Path;
use wince_sys::coredll::*;

use super::File;
use crate::io::{ErrorKind, Result};

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    share: Option<u32>,
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

impl OpenOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// CE extension. Defaults to FILE_SHARE_READ | FILE_SHARE_WRITE.
    /// Use zero to request exclusive access. Only these two flags are supported.
    pub fn share_mode(&mut self, mode: u32) -> &mut Self {
        self.share = Some(mode);
        self
    }

    pub fn read(&mut self, value: bool) -> &mut Self {
        self.read = value;
        self
    }

    pub fn write(&mut self, value: bool) -> &mut Self {
        self.write = value;
        self
    }

    /// Each write seeks to the end first. Concurrent appenders can overwrite
    /// one another. Use a single writer and File::sync_all for journals.
    pub fn append(&mut self, value: bool) -> &mut Self {
        self.append = value;
        self
    }

    pub fn truncate(&mut self, value: bool) -> &mut Self {
        self.truncate = value;
        self
    }

    pub fn create(&mut self, value: bool) -> &mut Self {
        self.create = value;
        self
    }

    pub fn create_new(&mut self, value: bool) -> &mut Self {
        self.create_new = value;
        self
    }

    pub fn open<P: AsRef<Path>>(&self, path: P) -> Result<File> {
        let writable = self.write || self.append;

        if !self.read && !writable {
            return Err(ErrorKind::InvalidInput.into());
        }

        if !writable && (self.create || self.create_new || self.truncate) {
            return Err(ErrorKind::InvalidInput.into());
        }

        if self.append && self.truncate && !self.create_new {
            return Err(ErrorKind::InvalidInput.into());
        }

        let mut access = 0;

        if self.read {
            access |= GENERIC_READ;
        }

        if writable {
            access |= GENERIC_WRITE;
        }

        let disposition = if self.create_new {
            CREATE_NEW
        } else {
            match (self.create, self.truncate) {
                (true, true) => CREATE_ALWAYS,
                (true, false) => OPEN_ALWAYS,
                (false, true) => TRUNCATE_EXISTING,
                (false, false) => OPEN_EXISTING,
            }
        };

        let allowed = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let share = self.share.unwrap_or(allowed);
        if share & !allowed != 0 {
            return Err(ErrorKind::InvalidInput.into());
        }
        File::open_inner(path.as_ref(), access, disposition, self.append, share)
    }
}
