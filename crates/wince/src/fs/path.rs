use crate::ffi::WideCString;
use crate::io::{ErrorKind, Result};
use crate::path::Path;
use wince_sys::types::MAX_PATH;

/// All public operations take literals. Only directory enumeration may
/// append a wildcard, after validating the parent.
pub(super) fn wide_path(path: &Path) -> Result<WideCString> {
    encode(path, false)
}
pub(super) fn search_pattern(path: &Path) -> Result<WideCString> {
    encode(path, true)
}
fn encode(path: &Path, search: bool) -> Result<WideCString> {
    let mut units = alloc::vec::Vec::new();
    if path.is_empty() {
        return Err(ErrorKind::InvalidInput.into());
    }
    for unit in path.as_os_str().encode_wide() {
        if matches!(unit, 0 | 42 | 63) || units.len() >= MAX_PATH - 1 {
            return Err(ErrorKind::InvalidInput.into());
        }
        units.push(if unit == b'/' as u16 {
            b'\\' as u16
        } else {
            unit
        });
    }
    if search {
        if units.last() != Some(&(b'\\' as u16)) {
            units.push(b'\\' as u16)
        }
        units.push(b'*' as u16);
        if units.len() >= MAX_PATH {
            return Err(ErrorKind::InvalidInput.into());
        }
    }
    WideCString::from_vec(units).ok_or_else(|| ErrorKind::InvalidInput.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::OsString;
    #[test]
    fn native_limits() {
        let max = "x".repeat(MAX_PATH - 3) + "😀";
        assert_eq!(wide_path(Path::new(&max)).unwrap().len(), MAX_PATH - 1);
        assert!(search_pattern(Path::new(&max)).is_err());
        assert!(wide_path(Path::new(&(max + "x"))).is_err());
        for p in ["", "a\0b", "*", "a?"] {
            assert!(wide_path(Path::new(p)).is_err())
        }
        let p = OsString::from_wide(&[97, 47, 0xd800]);
        assert_eq!(
            search_pattern(Path::new(&p)).unwrap().as_slice(),
            &[97, 92, 0xd800, 92, 42]
        );
    }
}
