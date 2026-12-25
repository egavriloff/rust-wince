use crate::ffi::WideCString;
use crate::io::{ErrorKind, Result};
use crate::path::Path;

pub(super) fn wide_path(path: &Path) -> Result<WideCString> {
    let path = path.as_str();

    if path.is_empty() {
        return Err(ErrorKind::InvalidInput.into());
    }

    WideCString::new(path).ok_or_else(|| ErrorKind::InvalidInput.into())
}
