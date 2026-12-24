use core::fmt;

use super::{PathBuf, is_separator};

#[repr(transparent)]
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Path(str);

impl Path {
    pub fn new<S: AsRef<str> + ?Sized>(path: &S) -> &Self {
        unsafe { &*(path.as_ref() as *const str as *const Self) }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_absolute(&self) -> bool {
        self.0.starts_with(is_separator)
    }

    pub fn is_relative(&self) -> bool {
        !self.is_absolute()
    }

    pub fn has_root(&self) -> bool {
        self.is_absolute()
    }

    pub fn file_name(&self) -> Option<&str> {
        let path = self.0.trim_end_matches(is_separator);
        let name = path.rsplit(is_separator).next()?;

        match name {
            "" | "." | ".." => None,
            _ => Some(name),
        }
    }

    pub fn file_stem(&self) -> Option<&str> {
        let name = self.file_name()?;

        match name.rfind('.') {
            Some(index) if index > 0 => Some(&name[..index]),
            _ => Some(name),
        }
    }

    pub fn extension(&self) -> Option<&str> {
        let name = self.file_name()?;
        let index = name.rfind('.')?;

        if index == 0 {
            return None;
        }

        Some(&name[index + 1..])
    }

    pub fn parent(&self) -> Option<&Path> {
        let path = self.0.trim_end_matches(is_separator);

        if path.is_empty() {
            return None;
        }

        match path.rfind(is_separator) {
            Some(index) => {
                let parent = path[..index].trim_end_matches(is_separator);

                if parent.is_empty() {
                    Some(Self::new(&path[..1]))
                } else {
                    Some(Self::new(parent))
                }
            }
            None => Some(Self::new("")),
        }
    }

    pub fn join<P: AsRef<Path>>(&self, path: P) -> PathBuf {
        let mut result = self.to_path_buf();
        result.push(path);
        result
    }

    pub fn to_path_buf(&self) -> PathBuf {
        PathBuf::from(self.as_str())
    }
}

impl AsRef<Path> for Path {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl AsRef<Path> for str {
    fn as_ref(&self) -> &Path {
        Path::new(self)
    }
}

impl AsRef<Path> for alloc::string::String {
    fn as_ref(&self) -> &Path {
        Path::new(self.as_str())
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
