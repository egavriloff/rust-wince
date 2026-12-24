use alloc::vec::Vec;

use crate::io::{ErrorKind, Result};
use crate::path::Path;

pub(super) fn wide_path(path: &Path) -> Result<Vec<u16>> {
    let path = path.as_str();

    if path.is_empty() || path.contains('\0') {
        return Err(ErrorKind::InvalidInput.into());
    }

    Ok(path.encode_utf16().chain(core::iter::once(0)).collect())
}
