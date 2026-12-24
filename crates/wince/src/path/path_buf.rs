use alloc::string::String;
use core::fmt;
use core::ops::Deref;

use super::{MAIN_SEPARATOR, Path, is_separator};

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PathBuf {
    inner: String,
}

impl PathBuf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn as_path(&self) -> &Path {
        Path::new(self.inner.as_str())
    }

    pub fn push<P: AsRef<Path>>(&mut self, path: P) {
        let path = path.as_ref();

        if path.as_str().is_empty() {
            return;
        }

        if path.is_absolute() {
            self.inner.clear();
        } else if !self.inner.is_empty() && !self.inner.ends_with(is_separator) {
            self.inner.push(MAIN_SEPARATOR);
        }

        self.inner.push_str(path.as_str());
    }

    pub fn pop(&mut self) -> bool {
        let Some(parent) = self.as_path().parent() else {
            return false;
        };

        let len = parent.as_str().len();

        self.inner.truncate(len);
        true
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }

    pub fn into_string(self) -> String {
        self.inner
    }
}

impl Deref for PathBuf {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.as_path()
    }
}

impl AsRef<Path> for PathBuf {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl From<&str> for PathBuf {
    fn from(path: &str) -> Self {
        Self {
            inner: String::from(path),
        }
    }
}

impl From<String> for PathBuf {
    fn from(path: String) -> Self {
        Self { inner: path }
    }
}

impl From<&Path> for PathBuf {
    fn from(path: &Path) -> Self {
        path.to_path_buf()
    }
}

impl fmt::Display for PathBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.inner.as_str())
    }
}
