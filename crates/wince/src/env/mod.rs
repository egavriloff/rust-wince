mod args;

use alloc::string::String;
use alloc::vec::Vec;
use core::ptr;

use wince_sys::env::GetCommandLineW;

use wince_sys::env::{GetModuleFileNameW, GetTempPathW};
use wince_sys::types::MAX_PATH;

use crate::ffi::WideCStr;
use crate::io::{Error, ErrorKind, Result};
use crate::path::PathBuf;

pub fn current_exe() -> Result<PathBuf> {
    let mut buffer = [0u16; MAX_PATH];

    let len =
        unsafe { GetModuleFileNameW(ptr::null_mut(), buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;

    decode_path(&buffer, len)
}

pub fn temp_dir() -> Result<PathBuf> {
    let mut buffer = [0u16; MAX_PATH];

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

    let path = wide.to_string().map_err(|_| ErrorKind::InvalidData)?;

    Ok(PathBuf::from(path.as_str()))
}

pub fn args() -> Result<alloc::vec::IntoIter<String>> {
    let exe = current_exe()?;
    let command = raw_command_line()?;

    let mut args = Vec::new();
    args.push(String::from(exe.as_path().as_str()));
    args.extend(args::parse(&command));

    Ok(args.into_iter())
}

pub fn raw_command_line() -> Result<String> {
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

    let wide = WideCStr::from_slice_with_nul(slice).ok_or(ErrorKind::InvalidData)?;

    wide.to_string().map_err(|_| ErrorKind::InvalidData.into())
}
