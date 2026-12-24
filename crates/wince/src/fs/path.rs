use alloc::vec::Vec;

use crate::io::{ErrorKind, Result};

pub(super) fn wide_path(path: &str) -> Result<Vec<u16>> {
    if path.is_empty() || path.contains('\0') {
        return Err(ErrorKind::InvalidInput.into());
    }

    Ok(path.encode_utf16().chain(core::iter::once(0)).collect())
}
