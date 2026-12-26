use super::{Iter, MAIN_SEPARATOR_STR, Path, sep};
use crate::ffi::{OsStr, OsString};
use alloc::{collections::TryReserveError, string::String};
use core::{borrow::Borrow, fmt, ops::Deref};

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PathBuf {
    inner: OsString,
}
impl PathBuf {
    pub const fn new() -> Self {
        Self {
            inner: OsString::new(),
        }
    }
    pub fn as_path(&self) -> &Path {
        Path::new(&self.inner)
    }
    pub fn as_mut_os_string(&mut self) -> &mut OsString {
        &mut self.inner
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self::from(OsString::with_capacity(capacity))
    }
    pub fn capacity(&self) -> usize {
        self.inner.capacity()
    }
    pub fn reserve(&mut self, n: usize) {
        self.inner.reserve(n)
    }
    pub fn reserve_exact(&mut self, n: usize) {
        self.inner.reserve_exact(n)
    }
    pub fn try_reserve(&mut self, n: usize) -> Result<(), TryReserveError> {
        self.inner.try_reserve(n)
    }
    pub fn try_reserve_exact(&mut self, n: usize) -> Result<(), TryReserveError> {
        self.inner.try_reserve_exact(n)
    }
    pub fn shrink_to_fit(&mut self) {
        self.inner.shrink_to_fit()
    }
    pub fn shrink_to(&mut self, min: usize) {
        self.inner.shrink_to(min)
    }
    pub fn push<P: AsRef<Path>>(&mut self, path: P) {
        let path = path.as_ref();
        if path.is_absolute() {
            self.clear()
        } else if self.bytes().last().is_some_and(|&b| !sep(b)) {
            self.inner.push(MAIN_SEPARATOR_STR)
        }
        self.inner.push(path)
    }
    pub fn pop(&mut self) -> bool {
        let Some(parent) = self.parent() else {
            return false;
        };
        let n = parent.bytes().len();
        self.inner.truncate(n);
        true
    }
    pub fn set_file_name<S: AsRef<OsStr>>(&mut self, name: S) {
        if self.file_name_os().is_some() {
            self.pop();
        }
        self.push(name.as_ref())
    }
    /// Panics if the extension contains a path separator.
    pub fn set_extension<S: AsRef<OsStr>>(&mut self, ext: S) -> bool {
        self.change_extension(ext.as_ref(), true)
    }
    /// Panics if the extension contains a path separator.
    pub fn add_extension<S: AsRef<OsStr>>(&mut self, ext: S) -> bool {
        self.change_extension(ext.as_ref(), false)
    }
    fn change_extension(&mut self, ext: &OsStr, replace: bool) -> bool {
        assert!(
            !ext.as_encoded_bytes().iter().copied().any(sep),
            "separator in extension"
        );
        let Some(name) = self.file_name_os() else {
            return false;
        };
        if !replace && ext.is_empty() {
            return true;
        }
        let end = self.bytes().iter().rposition(|&b| !sep(b)).unwrap() + 1;
        let keep = if replace {
            end - name.len() + self.file_stem_os().unwrap().len()
        } else {
            end
        };
        self.inner.truncate(keep);
        if !ext.is_empty() {
            self.inner.push(".");
            self.inner.push(ext)
        }
        true
    }
    pub fn clear(&mut self) {
        self.inner.clear()
    }
    pub fn into_os_string(self) -> OsString {
        self.inner
    }
    /// Legacy accessor. Panics on non-Unicode data. For fallible conversion
    /// use into_os_string().into_string().
    pub fn into_string(self) -> String {
        self.inner.into_string().expect("non-Unicode path")
    }
}
impl Deref for PathBuf {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.as_path()
    }
}
impl Borrow<Path> for PathBuf {
    fn borrow(&self) -> &Path {
        self
    }
}
impl AsRef<Path> for PathBuf {
    fn as_ref(&self) -> &Path {
        self
    }
}
impl AsRef<OsStr> for PathBuf {
    fn as_ref(&self) -> &OsStr {
        &self.inner
    }
}
impl From<OsString> for PathBuf {
    fn from(inner: OsString) -> Self {
        Self { inner }
    }
}
impl From<PathBuf> for OsString {
    fn from(p: PathBuf) -> Self {
        p.inner
    }
}
impl From<String> for PathBuf {
    fn from(s: String) -> Self {
        Self::from(OsString::from(s))
    }
}
impl<T: AsRef<OsStr> + ?Sized> From<&T> for PathBuf {
    fn from(s: &T) -> Self {
        Self::from(OsString::from(s))
    }
}
impl fmt::Display for PathBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_path().fmt(f)
    }
}
impl<P: AsRef<Path>> Extend<P> for PathBuf {
    fn extend<I: IntoIterator<Item = P>>(&mut self, iter: I) {
        for p in iter {
            self.push(p)
        }
    }
}
impl<P: AsRef<Path>> FromIterator<P> for PathBuf {
    fn from_iter<I: IntoIterator<Item = P>>(iter: I) -> Self {
        let mut p = Self::new();
        p.extend(iter);
        p
    }
}
impl<'a> IntoIterator for &'a PathBuf {
    type Item = &'a OsStr;
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
impl PartialEq<&Path> for PathBuf {
    fn eq(&self, p: &&Path) -> bool {
        self.as_path() == *p
    }
}
