use super::{Ancestors, Component, Components, Iter, PathBuf, StripPrefixError, sep};
use crate::ffi::{OsStr, OsString};
use alloc::{
    borrow::{Cow, ToOwned},
    string::String,
};
use core::fmt;

/// CE path. Equality and hashing retain the original spelling, including
/// repeated separators. Prefix/suffix operations compare components.
#[repr(transparent)]
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Path(OsStr);
impl Path {
    pub fn new<S: AsRef<OsStr> + ?Sized>(path: &S) -> &Self {
        // SAFETY: transparent wrapper with no additional invariants.
        unsafe { &*(path.as_ref() as *const OsStr as *const Self) }
    }
    pub(super) fn encoded(bytes: &[u8]) -> &Self {
        Self::new(OsStr::encoded(bytes))
    }
    pub(super) fn bytes(&self) -> &[u8] {
        self.0.as_encoded_bytes()
    }
    pub fn as_os_str(&self) -> &OsStr {
        &self.0
    }
    pub fn to_str(&self) -> Option<&str> {
        self.0.to_str()
    }
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        self.0.to_string_lossy()
    }
    /// Legacy UTF-8 accessor. Panics on unpaired surrogates. Prefer to_str.
    pub fn as_str(&self) -> &str {
        self.to_str().expect("non-Unicode path")
    }
    pub fn display(&self) -> impl fmt::Display + '_ {
        self
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn is_absolute(&self) -> bool {
        self.bytes().first().is_some_and(|&b| sep(b))
    }
    pub fn is_relative(&self) -> bool {
        !self.is_absolute()
    }
    pub fn has_root(&self) -> bool {
        self.is_absolute()
    }
    pub fn components(&self) -> Components<'_> {
        Components::new(self)
    }
    pub fn ancestors(&self) -> Ancestors<'_> {
        Ancestors(Some(self))
    }
    pub fn iter(&self) -> Iter<'_> {
        Iter(self.components())
    }
    pub fn parent(&self) -> Option<&Path> {
        let mut c = self.components();
        match c.next_back()? {
            Component::RootDir => None,
            _ => Some(c.as_path()),
        }
    }
    pub fn strip_prefix<P: AsRef<Path>>(&self, base: P) -> Result<&Path, StripPrefixError> {
        let mut c = self.components();
        for part in base.as_ref().components() {
            if c.next() != Some(part) {
                return Err(StripPrefixError(()));
            }
        }
        Ok(c.as_path())
    }
    pub fn trim_prefix<P: AsRef<Path>>(&self, base: P) -> &Path {
        self.strip_prefix(base).unwrap_or(self)
    }
    pub fn starts_with<P: AsRef<Path>>(&self, base: P) -> bool {
        self.strip_prefix(base).is_ok()
    }
    pub fn ends_with<P: AsRef<Path>>(&self, child: P) -> bool {
        let mut c = self.components();
        child
            .as_ref()
            .components()
            .rev()
            .all(|part| c.next_back() == Some(part))
    }
    /// Lossless final name. As in the original SDK, a final dot component
    /// denotes a directory and has no file name.
    pub fn file_name_os(&self) -> Option<&OsStr> {
        let name = self.bytes().rsplit(|&b| sep(b)).find(|s| !s.is_empty())?;
        if matches!(name, b"." | b"..") {
            None
        } else {
            Some(OsStr::encoded(name))
        }
    }
    /// Legacy UTF-8 view. Use file_name_os for arbitrary native names.
    pub fn file_name(&self) -> Option<&str> {
        self.file_name_os()?.to_str()
    }
    pub fn file_stem_os(&self) -> Option<&OsStr> {
        let name = self.file_name_os()?.as_encoded_bytes();
        let end = name
            .iter()
            .rposition(|&b| b == b'.')
            .filter(|&i| i != 0)
            .unwrap_or(name.len());
        Some(OsStr::encoded(&name[..end]))
    }
    pub fn file_stem(&self) -> Option<&str> {
        self.file_stem_os()?.to_str()
    }
    pub fn file_prefix(&self) -> Option<&OsStr> {
        let name = self.file_name_os()?.as_encoded_bytes();
        let end = name[1..]
            .iter()
            .position(|&b| b == b'.')
            .map_or(name.len(), |i| i + 1);
        Some(OsStr::encoded(&name[..end]))
    }
    pub fn extension_os(&self) -> Option<&OsStr> {
        let name = self.file_name_os()?.as_encoded_bytes();
        let i = name.iter().rposition(|&b| b == b'.')?;
        (i != 0).then(|| OsStr::encoded(&name[i + 1..]))
    }
    pub fn extension(&self) -> Option<&str> {
        self.extension_os()?.to_str()
    }
    pub fn join<P: AsRef<Path>>(&self, path: P) -> PathBuf {
        let mut p = self.to_path_buf();
        p.push(path);
        p
    }
    pub fn to_path_buf(&self) -> PathBuf {
        PathBuf::from(self.as_os_str())
    }
    pub fn with_file_name<S: AsRef<OsStr>>(&self, name: S) -> PathBuf {
        let mut p = self.to_path_buf();
        p.set_file_name(name);
        p
    }
    pub fn with_extension<S: AsRef<OsStr>>(&self, ext: S) -> PathBuf {
        let mut p = self.to_path_buf();
        p.set_extension(ext);
        p
    }
    pub fn with_added_extension<S: AsRef<OsStr>>(&self, ext: S) -> PathBuf {
        let mut p = self.to_path_buf();
        p.add_extension(ext);
        p
    }
    pub fn read_dir(&self) -> crate::io::Result<crate::fs::ReadDir> {
        crate::fs::read_dir(self)
    }
}
impl AsRef<Path> for Path {
    fn as_ref(&self) -> &Path {
        self
    }
}
impl AsRef<OsStr> for Path {
    fn as_ref(&self) -> &OsStr {
        &self.0
    }
}
impl AsRef<Path> for str {
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}
impl AsRef<Path> for String {
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}
impl AsRef<Path> for OsStr {
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}
impl AsRef<Path> for OsString {
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}
impl ToOwned for Path {
    type Owned = PathBuf;
    fn to_owned(&self) -> PathBuf {
        self.to_path_buf()
    }
}
impl<'a> IntoIterator for &'a Path {
    type Item = &'a OsStr;
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_lossy())
    }
}
impl Path {
    pub fn exists(&self) -> bool {
        self.try_exists().unwrap_or(false)
    }

    pub fn try_exists(&self) -> crate::io::Result<bool> {
        match crate::fs::metadata(self) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == crate::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn is_file(&self) -> bool {
        crate::fs::metadata(self).is_ok_and(|metadata| metadata.is_file())
    }

    pub fn is_dir(&self) -> bool {
        crate::fs::metadata(self).is_ok_and(|metadata| metadata.is_dir())
    }

    pub fn metadata(&self) -> crate::io::Result<crate::fs::Metadata> {
        crate::fs::metadata(self)
    }
}
