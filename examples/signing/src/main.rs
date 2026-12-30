#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use wince::certificates::{Access, CertStore, Location};
use wince::ffi::WideCString;
use wince::io::{ErrorKind, Result};
use wince_sys::coredll::{GetLastError, SetLastError};
use wince_sys::env::{FreeLibrary, GetProcAddressW, LoadLibraryW};
use wince_sys::window::GetModuleHandleW;

const MARKER: u32 = 0x5743_5347;

#[wince::main]
fn main() {
    let report = run().unwrap_or_else(|error| format!("Diagnostic error {error}"));
    let _ = wince::text_dialog("Windows CE signing diagnostic", &report);
}

fn run() -> Result<String> {
    let args: Vec<_> = wince::env::args()?.skip(1).collect();
    match args.as_slice() {
        [] => {
            let exe = wince::env::current_exe()?;
            if exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("trust-cab-probe.exe")) {
                Ok(trust_report())
            } else {
                probe_sibling("signing-fixture.dll")
            }
        }
        [operation] if operation == "trust" => Ok(trust_report()),
        [operation, variant] if operation == "fixture" => {
            let filename = match variant.as_str() {
                "unsigned" => "trust-unsigned.dll",
                "signed" => "trust-signed.dll",
                "absent" => "trust-absent.dll",
                _ => return Err(ErrorKind::InvalidInput.into()),
            };
            probe_sibling(filename)
        }
        [operation, path] if operation == "load" && path.starts_with('\\') => {
            let path = WideCString::new(path).ok_or(ErrorKind::InvalidInput)?;
            // SAFETY: the operator must supply an absolute path to the
            // SDK-built test DLL, a signed copy, or an absent test file.
            Ok(unsafe { probe(&path) })
        }
        [operation, path] if operation == "memory" => {
            let der = wince::fs::read(path.as_str())?;
            memory(&der)
        }
        [operation, name, location, path] if operation == "store" => {
            let location = match location.as_str() {
                "user" => Location::CurrentUser,
                "machine" => Location::LocalMachine,
                _ => return Err(ErrorKind::InvalidInput.into()),
            };
            let name = WideCString::new(name).ok_or(ErrorKind::InvalidInput)?;
            let der = wince::fs::read(path.as_str())?;
            let mut store = CertStore::system(&name, location, Access::ReadOnly)?;
            let found = store.contains_der(&der)?;
            let mut count = 0;
            store.for_each_der(|_| count += 1)?;
            Ok(format!("certificates={count}\nexact_der_match={found}\nexecution_level=unmeasured"))
        }
        _ => Ok("Usage\n  trust\n  fixture <unsigned|signed|absent>\n  load <absolute fixture path>\n  memory <certificate.der>\n  store <name> <user|machine> <certificate.der>".into()),
    }
}

fn probe_sibling(filename: &str) -> Result<String> {
    let exe = wince::env::current_exe()?;
    let parent = exe.parent().ok_or(ErrorKind::InvalidInput)?;
    let fixture = parent.join(filename);
    let path = WideCString::from_vec(fixture.as_os_str().encode_wide().collect())
        .ok_or(ErrorKind::InvalidInput)?;
    // SAFETY: the callers name only the documented sibling test fixtures.
    Ok(unsafe { probe(&path) })
}

fn trust_report() -> String {
    let exe = wince::env::current_exe();
    let module_name = WideCString::new("coredll.dll").unwrap();
    let name = WideCString::new("CeGetCurrentTrust").unwrap();
    // SAFETY: both names are NUL-terminated and the COREDLL handle is borrowed.
    let module = unsafe {
        SetLastError(0);
        GetModuleHandleW(module_name.as_ptr())
    };
    if module.is_null() {
        // SAFETY: capture the immediately preceding native failure.
        let error = unsafe { GetLastError() };
        return format!("CeGetCurrentTrust unavailable\nGetModuleHandleW error={error:#010x}");
    }
    // SAFETY: the borrowed process module and export name are live.
    let raw = unsafe {
        SetLastError(0);
        GetProcAddressW(module, name.as_ptr())
    };
    if raw.is_null() {
        // SAFETY: capture the immediately preceding native failure.
        let error = unsafe { GetLastError() };
        return format!("CeGetCurrentTrust unavailable\nGetProcAddressW error={error:#010x}");
    }
    // SAFETY: the documented CE export takes no arguments and returns a DWORD.
    let level = unsafe {
        let query = core::mem::transmute::<_, unsafe extern "system" fn() -> u32>(raw);
        query()
    };
    let label = match level {
        0 => "OEM_CERTIFY_FALSE",
        1 => "OEM_CERTIFY_RUN",
        2 => "OEM_CERTIFY_TRUST",
        _ => "unknown",
    };
    let path = match exe {
        Ok(path) => format!("{}", path.display()),
        Err(error) => format!("Executable path unavailable ({error})"),
    };
    format!("{path}\nCeGetCurrentTrust={level} ({label})\nCurrent process only")
}

fn memory(der: &[u8]) -> Result<String> {
    let mut store = CertStore::memory()?;
    let initially_empty = !store.contains_der(der)?;
    let invalid = store.add_der(&[0x30, 0x00]).err();
    store.add_der(der)?;
    let duplicate = store.add_der(der).err();
    let found = store.contains_der(der)?;
    let mut count = 0;
    store.for_each_der(|_| count += 1)?;
    let pass = initially_empty && invalid.is_some() && duplicate.is_some() && found && count == 1;
    Ok(format!(
        "memory_pass={pass}\ninitially_empty={initially_empty}\ninvalid_der={invalid:?}\nduplicate={duplicate:?}\nexact_der_match={found}\ncertificates={count}"
    ))
}

/// The path must point to the SDK's known fixture (or an absent file). The
/// fixture export takes no arguments and returns a u32 in r0.
unsafe fn probe(path: &WideCString) -> String {
    let path_text = String::from_utf16_lossy(path.as_slice());
    let mut report = format!("{}\n\nDLL: {path_text}\n", trust_report());
    // SAFETY: live, terminated path to the operator-selected fixture.
    let module = unsafe {
        SetLastError(0);
        LoadLibraryW(path.as_ptr())
    };
    if module.is_null() {
        // SAFETY: this is the immediately preceding loader failure.
        let error = unsafe { GetLastError() };
        let _ = write!(report, "LoadLibraryW failed, GetLastError={error:#010x}");
        return report;
    }
    let _ = writeln!(report, "LoadLibraryW succeeded");
    for (name, expected) in [("WinceSigningMarker", true), ("WinceSigningMissing", false)] {
        let wide = WideCString::new(name).unwrap();
        // SAFETY: live module reference and terminated export name.
        let address = unsafe {
            SetLastError(0);
            GetProcAddressW(module, wide.as_ptr())
        };
        if address.is_null() {
            // SAFETY: this is the immediately preceding lookup failure.
            let error = unsafe { GetLastError() };
            let _ = writeln!(report, "{name} lookup failed, GetLastError={error:#010x}");
        } else if expected {
            // SAFETY: only the known fixture export is called, with its ABI.
            let marker = unsafe {
                let function =
                    core::mem::transmute::<_, unsafe extern "system" fn() -> u32>(address);
                function()
            };
            let _ = writeln!(
                report,
                "{name} returned {marker:#010x}, match={}",
                marker == MARKER
            );
        } else {
            let _ = writeln!(report, "{name} unexpectedly resolved");
        }
    }
    // SAFETY: the loader reference is owned and no export is used after this.
    let released = unsafe {
        SetLastError(0);
        FreeLibrary(module)
    };
    if released == 0 {
        // SAFETY: this is the immediately preceding release failure.
        let error = unsafe { GetLastError() };
        let _ = writeln!(report, "FreeLibrary failed, GetLastError={error:#010x}");
    } else {
        let _ = writeln!(report, "FreeLibrary succeeded");
    }
    let _ = writeln!(report, "execution_level=unmeasured");
    report
}
