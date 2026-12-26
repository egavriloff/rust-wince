//! CE supplies the command tail separately from the executable name.
//! Queries remain fallible. There is no verified desktop environment
//! block or working directory on this profile.
pub(crate) mod args;

use alloc::string::String;
use alloc::vec::Vec;
use core::ptr;

use wince_sys::env::GetCommandLineW;

use wince_sys::env::{GetModuleFileNameW, GetTempPathW};
use wince_sys::types::MAX_PATH;

use crate::ffi::{OsString, WideCStr};
use crate::io::{Error, ErrorKind, Result};
use crate::path::PathBuf;

/// Lossless executable path. Truncated MAX_PATH results are InvalidData.
pub fn current_exe() -> Result<PathBuf> {
    let mut buffer = [0u16; MAX_PATH];

    // SAFETY: null selects this image and the writable buffer holds MAX_PATH units.
    let len =
        unsafe { GetModuleFileNameW(ptr::null_mut(), buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;

    decode_path(&buffer, len)
}

/// Lossless temporary path. CE query failures are propagated.
pub fn temp_dir() -> Result<PathBuf> {
    let mut buffer = [0u16; MAX_PATH];

    // SAFETY: the count is the writable buffer length in WCHARs.
    let len = unsafe { GetTempPathW(buffer.len() as u32, buffer.as_mut_ptr()) } as usize;

    decode_path(&buffer, len)
}

fn decode_path(buffer: &[u16], len: usize) -> Result<PathBuf> {
    if len == 0 {
        return Err(Error::last_os_error());
    }

    if len >= buffer.len() {
        return Err(ErrorKind::InvalidData.into());
    }

    let wide = WideCStr::from_slice_with_nul(&buffer[..=len]).ok_or(ErrorKind::InvalidData)?;

    Ok(PathBuf::from(OsString::from_wide(wide.as_slice())))
}

pub type Args = alloc::vec::IntoIter<String>;
pub type ArgsOs = alloc::vec::IntoIter<OsString>;

/// Owned snapshot including current_exe as argv[0]. Preserves lone surrogates.
pub fn args_os() -> Result<ArgsOs> {
    let mut result = Vec::new();
    result.push(current_exe()?.into_os_string());
    result.extend(
        args::parse(command_units()?)
            .into_iter()
            .map(|a| OsString::from_wide(&a)),
    );
    Ok(result.into_iter())
}

/// Eagerly rejects any non-Unicode argument with InvalidData.
pub fn args() -> Result<Args> {
    let items = args_os()?
        .map(|s| s.into_string().map_err(|_| ErrorKind::InvalidData.into()))
        .collect::<Result<Vec<_>>>()?;
    Ok(items.into_iter())
}

/// Unparsed CE command tail, excluding the executable.
pub fn raw_command_line_os() -> Result<OsString> {
    Ok(OsString::from_wide(command_units()?))
}
pub fn raw_command_line() -> Result<String> {
    String::from_utf16(command_units()?).map_err(|_| ErrorKind::InvalidData.into())
}

fn command_units() -> Result<&'static [u16]> {
    // SAFETY: CE owns a readable, terminated command line for process life.
    // The SDK never mutates this storage.
    let ptr = unsafe { GetCommandLineW() };

    if ptr.is_null() {
        return Err(ErrorKind::InvalidData.into());
    }

    // SAFETY: Windows CE provides a nul-terminated command line.
    let slice = unsafe {
        let mut len = 0;

        while *ptr.add(len) != 0 {
            len += 1;
        }

        core::slice::from_raw_parts(ptr, len + 1)
    };

    Ok(&slice[..slice.len() - 1])
}

#[test]
fn path_limits() {
    assert_eq!(
        decode_path(&[92, 0xd800, 0], 2)
            .unwrap()
            .as_os_str()
            .encode_wide()
            .collect::<Vec<_>>(),
        [92, 0xd800]
    );
    for (buf, n) in [([92, 0, 0], 2), ([92, 1, 1], 2), ([92, 1, 0], 3)] {
        assert_eq!(
            decode_path(&buf, n).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}
