#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

use alloc::format;
use core::{ffi::c_void, fmt, ptr};
use wince::ffi::WideCString;
use wince::fs::File;
use wince::io::{Error, ErrorKind, Result, Write as _};
use wince::path::Path;
use wince_sys::coredll::SetLastError;
use wince_sys::env::{FreeLibrary, GetProcAddressW, LoadLibraryW};
use wince_sys::types::FALSE;
use wince_sys::window::HINSTANCE;

const DLL: &str = "rust-smoke-wince.dll";
const REPORT: &str = "dll-smoke-report.txt";

type Version = unsafe extern "C" fn() -> u32;
type Add = unsafe extern "C" fn(u32, u32) -> u32;
type Transform = unsafe extern "C" fn(*mut u8, u32, u32) -> i32;

#[wince::main]
fn main() {
    let (message, exit) = match run() {
        Ok(true) => (
            format!("DLL smoke test PASS\nSee {REPORT} beside the EXE."),
            0,
        ),
        Ok(false) => (
            format!("DLL smoke test FAIL\nSee {REPORT} beside the EXE."),
            1,
        ),
        Err(error) => (
            format!("DLL smoke test incomplete. {error}\nCheck {REPORT} beside the EXE."),
            1,
        ),
    };
    wince::message_box(&message);
    if exit != 0 {
        wince::process::exit(exit);
    }
}

fn run() -> Result<bool> {
    let exe = wince::env::current_exe()?;
    let dir = exe.parent().ok_or(ErrorKind::InvalidInput)?;
    let dll = dir.join(DLL);
    let mut report = File::create(dir.join(REPORT))?;
    record(&mut report, format_args!("EXE {exe}\nDLL {dll}"))?;

    // SAFETY: the operator deploys the built DLL and EXE together in a private
    // app directory. The absolute sibling path selects the known ABI fixture.
    let passed = unsafe { test_library(&dll, &mut report) }?;
    let outcome = if passed { "PASS" } else { "FAIL" };
    record(&mut report, format_args!("RESULT {outcome}"))?;
    Ok(passed)
}

/// The DLL at the supplied path must be the companion smoke fixture.
unsafe fn test_library(path: &Path, report: &mut File) -> Result<bool> {
    let wide = WideCString::from_vec(path.as_os_str().encode_wide().collect())
        .ok_or(ErrorKind::InvalidInput)?;
    record(report, format_args!("Calling LoadLibraryW"))?;
    // SAFETY: the NUL-terminated absolute path lives through the call.
    let module = unsafe {
        SetLastError(0);
        LoadLibraryW(wide.as_ptr())
    };
    if module.is_null() {
        let error = Error::last_os_error();
        record(
            report,
            format_args!("FAIL LoadLibraryW GetLastError={}", error_code(error)),
        )?;
        return Ok(false);
    }

    // SAFETY: this is the live reference to the known companion DLL.
    let result = unsafe { test_exports(module, report) };
    // SAFETY: the exports are no longer in use. Release the sole owned reference
    // even if an export check or a report write failed.
    let released = unsafe {
        SetLastError(0);
        FreeLibrary(module)
    };
    let free_error = (released == FALSE).then(Error::last_os_error);
    if let Some(error) = free_error {
        record(
            report,
            format_args!("FAIL FreeLibrary GetLastError={}", error_code(error)),
        )?;
    } else {
        record(report, format_args!("OK FreeLibrary"))?;
    }
    Ok(result? && free_error.is_none())
}

/// The module must be a live reference to the companion DLL.
unsafe fn test_exports(module: HINSTANCE, report: &mut File) -> Result<bool> {
    record(report, format_args!("OK LoadLibraryW"))?;
    // SAFETY: all lookups use this live module. Only the exact exports of this
    // fixture are cast, using their declared signatures and ARM calling state.
    let Some(address) = (unsafe { lookup(module, "RustSmokeVersion", report) })? else {
        return Ok(false);
    };
    let version = unsafe { core::mem::transmute::<_, Version>(address) };
    if !check(report, "RustSmokeVersion", unsafe { version() }, 1)? {
        return Ok(false);
    }

    let Some(address) = (unsafe { lookup(module, "RustSmokeAdd", report) })? else {
        return Ok(false);
    };
    let add = unsafe { core::mem::transmute::<_, Add>(address) };
    let mut passed = check(report, "add(17, 25)", unsafe { add(17, 25) }, 42)?;
    passed &= check(report, "add(MAX, 2)", unsafe { add(u32::MAX, 2) }, 1)?;

    let Some(address) = (unsafe { lookup(module, "RustSmokeTransform", report) })? else {
        return Ok(false);
    };
    let transform = unsafe { core::mem::transmute::<_, Transform>(address) };
    let mut bytes = [0xaa, 0x00, 0x7f, 0x80, 0xff, 0xbb];
    let payload = bytes[1..5].as_mut_ptr();
    record(report, format_args!("Buffer before call {bytes:02x?}"))?;
    // SAFETY: payload covers four initialized writable bytes with a guard on
    // each side. The DLL retains no pointer. Rejected cases access no memory.
    let status = unsafe { transform(payload, 4, 4) };
    passed &= check(report, "transform(len=4, capacity=4)", status, 0)?;
    let expected = [0xaa, 0x01, 0x7d, 0x84, 0xf7, 0xbb];
    passed &= check(report, "transformed buffer and guards", bytes, expected)?;
    // Obtain a fresh exclusive pointer after inspecting the buffer.
    let payload = bytes[1..5].as_mut_ptr();
    let status = unsafe { transform(payload, 4, 3) };
    passed &= check(report, "transform(len=4, capacity=3)", status, -2)?;
    passed &= check(report, "buffer after rejected length", bytes, expected)?;
    passed &= check(
        report,
        "transform(NULL, 1, 1)",
        unsafe { transform(ptr::null_mut(), 1, 1) },
        -1,
    )?;
    passed &= check(
        report,
        "transform(NULL, 0, 0)",
        unsafe { transform(ptr::null_mut(), 0, 0) },
        0,
    )?;
    Ok(passed)
}

/// The supplied module must be live throughout the lookup.
unsafe fn lookup(
    module: HINSTANCE,
    export: &str,
    report: &mut File,
) -> Result<Option<*mut c_void>> {
    let name = WideCString::new(export).ok_or(ErrorKind::InvalidInput)?;
    // SAFETY: the live module and terminated UTF-16 name meet the CE API contract.
    let address = unsafe {
        SetLastError(0);
        GetProcAddressW(module, name.as_ptr())
    };
    if address.is_null() {
        let error = Error::last_os_error();
        record(
            report,
            format_args!(
                "FAIL GetProcAddressW {export} GetLastError={}",
                error_code(error)
            ),
        )?;
        Ok(None)
    } else {
        record(
            report,
            format_args!("OK GetProcAddressW {export} address={address:p}"),
        )?;
        Ok(Some(address))
    }
}

fn error_code(error: Error) -> u32 {
    // All callers pass the immediate result of Error::last_os_error().
    error.raw_os_error().unwrap() as u32
}

fn check<T: PartialEq + fmt::Debug>(
    report: &mut File,
    label: &str,
    actual: T,
    expected: T,
) -> Result<bool> {
    let passed = actual == expected;
    let outcome = if passed { "OK" } else { "FAIL" };
    record(
        report,
        format_args!("{outcome} {label} actual={actual:?} expected={expected:?}"),
    )?;
    Ok(passed)
}

fn record(report: &mut File, line: fmt::Arguments<'_>) -> Result<()> {
    writeln!(report, "{line}")?;
    report.sync_all()
}
