use alloc::{format, string::String, vec::Vec};
use wince::ffi::WideCString;
use wince::io::{Error, ErrorKind, Result};
use wince::path::Path;
use wince_sys::coredll::{FindClose, GetLastError, SetLastError};
use wince_sys::device::{DEVICE_SEARCH_BY_LEGACY_NAME, DEVMGR_DEVICE_INFORMATION};
use wince_sys::env::GetProcAddressW;
use wince_sys::types::{BOOL, DWORD, FALSE, HANDLE, INVALID_HANDLE_VALUE, LPCVOID, MAX_PATH};
use wince_sys::window::GetModuleHandleW;

type FirstDevice =
    unsafe extern "system" fn(DWORD, LPCVOID, *mut DEVMGR_DEVICE_INFORMATION) -> HANDLE;
type NextDevice = unsafe extern "system" fn(HANDLE, *mut DEVMGR_DEVICE_INFORMATION) -> BOOL;

fn resolve() -> core::result::Result<(FirstDevice, NextDevice), (&'static str, u32)> {
    let coredll = WideCString::new("coredll.dll").unwrap();
    // SAFETY: the name is terminated and the module handle is borrowed.
    let module = unsafe {
        SetLastError(0);
        GetModuleHandleW(coredll.as_ptr())
    };
    if module.is_null() {
        return Err(("GetModuleHandleW(COREDLL)", unsafe { GetLastError() }));
    }
    let export = |symbol| {
        let name = WideCString::new(symbol).unwrap();
        // SAFETY: the borrowed module and terminated name live through lookup.
        let address = unsafe {
            SetLastError(0);
            GetProcAddressW(module, name.as_ptr())
        };
        if address.is_null() {
            Err((symbol, unsafe { GetLastError() }))
        } else {
            Ok(address)
        }
    };
    // SAFETY: these names have the checked Windows CE Device Manager ABI.
    let first = unsafe { core::mem::transmute::<_, FirstDevice>(export("FindFirstDevice")?) };
    let next = unsafe { core::mem::transmute::<_, NextDevice>(export("FindNextDevice")?) };
    Ok((first, next))
}

use crate::native::{ce_version, code, trust};
use crate::protocol::{json_string, number};
use crate::report::Report;

fn blank() -> DEVMGR_DEVICE_INFORMATION {
    DEVMGR_DEVICE_INFORMATION {
        dwSize: core::mem::size_of::<DEVMGR_DEVICE_INFORMATION>() as u32,
        hDevice: core::ptr::null_mut(),
        hParentDevice: core::ptr::null_mut(),
        szLegacyName: [0; 6],
        szDeviceKey: [0; MAX_PATH],
        szDeviceName: [0; MAX_PATH],
        szBusName: [0; MAX_PATH],
    }
}

fn name(field: &[u16]) -> String {
    let count = field
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(field.len());
    String::from_utf16_lossy(&field[..count])
}

fn devices(pattern: &WideCString) -> (Vec<[String; 4]>, &'static str, Option<u32>, Option<u32>) {
    let (first, next) = match resolve() {
        Ok(functions) => functions,
        Err((operation, code)) => return (Vec::new(), operation, Some(code), None),
    };
    let mut info = blank();
    // SAFETY: the terminated pattern and writable, initialized CE record
    // live through the call. Device handles in the record are borrowed.
    let search = unsafe {
        SetLastError(0);
        first(
            DEVICE_SEARCH_BY_LEGACY_NAME,
            pattern.as_ptr().cast(),
            &mut info,
        )
    };
    if search == INVALID_HANDLE_VALUE || search.is_null() {
        return (
            Vec::new(),
            "FindFirstDevice",
            Some(unsafe { GetLastError() }),
            None,
        );
    }
    let mut found = Vec::new();
    let (end, error) = loop {
        found.push([
            name(&info.szLegacyName),
            name(&info.szDeviceKey),
            name(&info.szDeviceName),
            name(&info.szBusName),
        ]);
        if found.len() == 32 {
            break ("record limit", None);
        }
        info = blank();
        // SAFETY: the search reference remains owned and the row is writable.
        let ok = unsafe {
            SetLastError(0);
            next(search, &mut info)
        };
        if ok == FALSE {
            break ("FindNextDevice", Some(unsafe { GetLastError() }));
        }
    };
    // SAFETY: FindClose releases the owned enumeration reference exactly once.
    let close = if unsafe { FindClose(search) } == FALSE {
        code(&Error::last_os_error())
    } else {
        None
    };
    (found, end, error, close)
}

pub fn snapshot(bundle: &Path, pattern: &str, file: &Path) -> Result<String> {
    let query = WideCString::new(pattern).ok_or(ErrorKind::InvalidInput)?;
    if !file.is_absolute() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut report = Report::new(bundle, "device-snapshot")?;
    let (json, text) = ce_version();
    report.record("device", "version", &json, &text)?;
    let obs = trust();
    report.record(
        "device",
        "diagnostic_process_trust",
        &format!("\"observation\":{}", obs.json()),
        &obs.text(),
    )?;
    match file.metadata() {
        Ok(meta) => report.record(
            "file",
            &format!("{file}"),
            &format!("\"size\":{},\"is_file\":{}", meta.len(), meta.is_file()),
            &format!("{} bytes, regular file {}", meta.len(), meta.is_file()),
        )?,
        Err(error) => report.record(
            "file",
            &format!("{file}"),
            &format!(
                "\"native_code\":{},\"error\":{}",
                number(code(&error)),
                json_string(&format!("{error}"))
            ),
            &format!("{error}"),
        )?,
    }
    let (found, end, error, close) = devices(&query);
    for [legacy, key, device, bus] in &found {
        report.record(
            "device_manager",
            legacy,
            &format!(
                "\"key\":{},\"device\":{},\"bus\":{}",
                json_string(key),
                json_string(device),
                json_string(bus)
            ),
            &format!("{key}\n  device {device}\n  bus {bus}"),
        )?;
    }
    report.record(
        "search",
        pattern,
        &format!(
            "\"count\":{},\"ended_at\":{},\"native_code\":{},\"close_error\":{}",
            found.len(),
            json_string(end),
            number(error),
            number(close)
        ),
        &format!(
            "{} matching rows. End {end}, code {error:?}, close error {close:?}.",
            found.len()
        ),
    )?;
    let dir = report.finish(close.is_none() && end != "record limit")?;
    Ok(format!(
        "{} matching Device Manager entries for {pattern}\nEnd {end}, native code {error:?}\n\nReports in {dir}",
        found.len()
    ))
}
