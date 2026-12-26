use super::{Path, sep};
use crate::ffi::OsStr;
use core::{fmt, iter::FusedIterator};

/// CE has one root and no drive or UNC prefixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component<'a> {
    RootDir,
    CurDir,
    ParentDir,
    Normal(&'a OsStr),
}
impl<'a> Component<'a> {
    pub fn as_os_str(self) -> &'a OsStr {
        match self {
            Self::RootDir => OsStr::new("\\"),
            Self::CurDir => OsStr::new("."),
            Self::ParentDir => OsStr::new(".."),
            Self::Normal(name) => name,
        }
    }
}
impl AsRef<OsStr> for Component<'_> {
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl AsRef<Path> for Component<'_> {
    fn as_ref(&self) -> &Path {
        Path::new(self.as_os_str())
    }
}

#[derive(Clone, Debug)]
pub struct Components<'a> {
    rest: &'a [u8],
    start: bool,
}
impl<'a> Components<'a> {
    pub(super) fn new(p: &'a Path) -> Self {
        Self {
            rest: p.bytes(),
            start: true,
        }
    }
    // Retain original separators inside the remaining range. Ignore empty
    // parts and non-leading dots at either end, even during mixed iteration.
    fn trim(&mut self) {
        if !self.start {
            while let Some(&b) = self.rest.first() {
                if sep(b) || (b == b'.' && self.rest.get(1).is_none_or(|&b| sep(b))) {
                    self.rest = &self.rest[1..]
                } else {
                    break;
                }
            }
        }
        let min = usize::from(self.start);
        while self.rest.len() > min {
            let i = self.rest.len() - 1;
            if sep(self.rest[i]) || (self.rest[i] == b'.' && (i == 0 || sep(self.rest[i - 1]))) {
                self.rest = &self.rest[..i]
            } else {
                break;
            }
        }
    }
    pub fn as_path(&self) -> &'a Path {
        let mut c = self.clone();
        c.trim();
        Path::encoded(c.rest)
    }
    fn part(bytes: &'a [u8]) -> Component<'a> {
        match bytes {
            b"." => Component::CurDir,
            b".." => Component::ParentDir,
            _ => Component::Normal(OsStr::encoded(bytes)),
        }
    }
}
impl<'a> Iterator for Components<'a> {
    type Item = Component<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.trim();
        let &first = self.rest.first()?;
        self.start = false;
        if sep(first) {
            self.rest = &self.rest[1..];
            return Some(Component::RootDir);
        }
        let i = self
            .rest
            .iter()
            .position(|&b| sep(b))
            .unwrap_or(self.rest.len());
        let (part, rest) = self.rest.split_at(i);
        self.rest = rest;
        Some(Self::part(part))
    }
}
impl DoubleEndedIterator for Components<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.trim();
        if self.rest.len() <= 1 {
            return self.next();
        }
        let i = self.rest.iter().rposition(|&b| sep(b)).map_or(0, |i| i + 1);
        let (rest, part) = self.rest.split_at(i);
        self.rest = rest;
        Some(Self::part(part))
    }
}
impl FusedIterator for Components<'_> {}
#[derive(Clone, Debug)]
pub struct Iter<'a>(pub(super) Components<'a>);
impl<'a> Iter<'a> {
    pub fn as_path(&self) -> &'a Path {
        self.0.as_path()
    }
}
impl<'a> Iterator for Iter<'a> {
    type Item = &'a OsStr;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(Component::as_os_str)
    }
}
impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(Component::as_os_str)
    }
}
impl FusedIterator for Iter<'_> {}
#[derive(Clone, Debug)]
pub struct Ancestors<'a>(pub(super) Option<&'a Path>);
impl<'a> Iterator for Ancestors<'a> {
    type Item = &'a Path;
    fn next(&mut self) -> Option<Self::Item> {
        let p = self.0?;
        self.0 = p.parent();
        Some(p)
    }
}
impl FusedIterator for Ancestors<'_> {}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripPrefixError(pub(super) ());
impl fmt::Display for StripPrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("prefix not found")
    }
}
impl core::error::Error for StripPrefixError {}
