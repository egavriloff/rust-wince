#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use core::fmt::Write as _;
use wince::certificates::{Access, CertStore, Location, system_stores};
use wince::ffi::WideCString;
use wince::fs::File;
use wince::io::{Error, ErrorKind, Read, Result, Write as _};

const LIMIT: usize = 1024 * 1024;
const HELP: &str = "Commands\n  stores\n  diagnostics\n  list <user|machine> <store>\n  export <user|machine> <store> <index> <new.der>\n  import <user|machine> <store> <file.der>\n  remove <user|machine> <store> <exact.der>\n  memory <file.der>";

#[wince::main]
fn main() {
    let (report, failed) = match run() {
        Ok(report) => (report, false),
        Err(error) => (format!("Operation failed: {}", diagnostic(&error)), true),
    };
    if wince::text_dialog("Certificate Manager", &report).is_err() {
        wince::message_box(&report);
    }
    if failed {
        wince::process::exit(1);
    }
}

fn diagnostic(error: &Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("{error} (native {:#010x})", code as u32),
        None => format!("{error}"),
    }
}

fn read_der(path: &str) -> Result<Vec<u8>> {
    let mut der = Vec::new();
    File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut der)?;
    if der.is_empty() || der.len() > LIMIT {
        return Err(ErrorKind::InvalidInput.into());
    }
    Ok(der)
}

fn location(s: &str) -> Result<Location> {
    match s {
        "user" => Ok(Location::CurrentUser),
        "machine" => Ok(Location::LocalMachine),
        _ => Err(ErrorKind::InvalidInput.into()),
    }
}

fn open(location_name: &str, store: &str, access: Access) -> Result<CertStore> {
    let store = WideCString::new(store).ok_or(ErrorKind::InvalidInput)?;
    CertStore::system(&store, location(location_name)?, access)
}

fn stores() -> String {
    let mut output = String::new();
    for scope in [Location::CurrentUser, Location::LocalMachine] {
        let _ = writeln!(output, "{scope:?}");
        match system_stores(scope) {
            Ok(stores) if stores.is_empty() => output.push_str("  (empty)\n"),
            Ok(stores) => {
                for store in stores {
                    let _ = writeln!(output, "  {}", String::from_utf16_lossy(store.as_slice()));
                }
            }
            Err(error) => {
                let _ = writeln!(output, "  {}", diagnostic(&error));
            }
        }
    }
    output
}

fn trust() -> String {
    use core::ptr::null_mut;
    use wince_sys::env::GetProcAddressW;
    use wince_sys::window::GetModuleHandleW;

    let module_name = WideCString::new("coredll.dll").unwrap();
    let name = WideCString::new("CeGetCurrentTrust").unwrap();
    // SAFETY: the terminated names are live and COREDLL is borrowed.
    let raw = unsafe {
        let module = GetModuleHandleW(module_name.as_ptr());
        if module.is_null() {
            null_mut()
        } else {
            GetProcAddressW(module, name.as_ptr())
        }
    };
    let observed = if raw.is_null() {
        format!("unavailable ({})", diagnostic(&Error::last_os_error()))
    } else {
        // SAFETY: the named CE export takes no arguments and returns a DWORD.
        let query = unsafe { core::mem::transmute::<_, unsafe extern "system" fn() -> u32>(raw) };
        let level = unsafe { query() };
        format!(
            "{level} ({})",
            match level {
                0 => "OEM_CERTIFY_FALSE",
                1 => "OEM_CERTIFY_RUN",
                2 => "OEM_CERTIFY_TRUST",
                _ => "unknown",
            }
        )
    };
    format!(
        "CeGetCurrentTrust={observed}\nThis is the current process trust level.\nUse the authorized desktop management channel to query device policy and execution trust stores."
    )
}

fn confirm_remove(scope: &str, store: &str, der: &[u8]) -> Result<bool> {
    // Parse the public input in memory so the confirmation identifies it.
    let mut memory = CertStore::memory()?;
    memory.add_der(der)?;
    let mut subject = String::new();
    let mut issuer = String::new();
    memory.inspect(|certificate| {
        subject = certificate.subject;
        issuer = certificate.issuer;
        Ok(())
    })?;
    let message = WideCString::new(&format!(
        "Remove the exact input certificate from {scope}/{store}?\nSubject: {subject}\nIssuer: {issuer}"
    )).ok_or(ErrorKind::InvalidData)?;
    let title = WideCString::new("Confirm certificate removal").unwrap();
    // SAFETY: both UTF-16 strings remain live through the modal call.
    let answer = unsafe {
        wince_sys::coredll::MessageBoxW(
            core::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            4 | 256,
        )
    };
    match answer {
        6 => Ok(true),
        7 => Ok(false),
        0 => Err(Error::last_os_error()),
        _ => Ok(false),
    }
}

fn run() -> Result<String> {
    let args: Vec<_> = wince::env::args()?.skip(1).collect();
    match args.as_slice() {
        [] => Ok(format!("{}\n\n{}\n\n{HELP}", trust(), stores())),
        [op] if op == "stores" => Ok(stores()),
        [op] if op == "diagnostics" => Ok(trust()),
        [op, scope, name] if op == "list" => {
            let mut store = open(scope, name, Access::ReadOnly)?;
            let mut output = format!("{scope}/{name}\n");
            let mut index = 0;
            store.inspect(|cert| {
                let _ = writeln!(
                    output,
                    "[{index}] {}\n  Issuer: {}\n  DER bytes: {}",
                    cert.subject,
                    cert.issuer,
                    cert.der.len()
                );
                index += 1;
                Ok(())
            })?;
            let _ = writeln!(output, "Certificates: {index}");
            Ok(output)
        }
        [op, scope, name, index, path] if op == "export" => {
            let wanted = index
                .parse::<usize>()
                .map_err(|_| ErrorKind::InvalidInput)?;
            let mut store = open(scope, name, Access::ReadOnly)?;
            let mut index = 0;
            let mut selected = None;
            store.for_each_der(|der| {
                if index == wanted && der.len() <= LIMIT {
                    selected = Some(der.to_vec());
                }
                index += 1;
            })?;
            let selected = selected.ok_or(ErrorKind::NotFound)?;
            let mut output = File::create_new(path.as_str())?;
            // A failed write can leave an incomplete newly created file.
            output.write_all(&selected)?;
            output.sync_all()?;
            Ok(format!(
                "Exported {path}\nIndex refers to the current enumeration. Verify the exported certificate on the host."
            ))
        }
        [op, scope, name, path] if op == "import" => {
            let der = read_der(path)?;
            open(scope, name, Access::ReadWrite)?.add_der(&der)?;
            Ok("Imported one public DER certificate.".into())
        }
        [op, scope, name, path] if op == "remove" => {
            let der = read_der(path)?;
            if !open(scope, name, Access::ReadOnly)?.contains_der(&der)? {
                return Err(ErrorKind::NotFound.into());
            }
            if !confirm_remove(scope, name, &der)? {
                return Ok("Cancelled.".into());
            }
            if !open(scope, name, Access::ReadWrite)?.remove_der(&der)? {
                return Err(ErrorKind::NotFound.into());
            }
            Ok("Removed one exact DER match.".into())
        }
        [op, path] if op == "memory" => {
            let der = read_der(path)?;
            let mut memory = CertStore::memory()?;
            memory.add_der(&der)?;
            let mut count = 0;
            memory.inspect(|cert| {
                if cert.der != der {
                    return Err(ErrorKind::InvalidData.into());
                }
                count += 1;
                Ok(())
            })?;
            if count != 1
                || !memory.remove_der(&der)?
                || memory.contains_der(&der)?
                || memory.remove_der(&der)?
            {
                return Err(ErrorKind::InvalidData.into());
            }
            Ok("Memory certificate import, inspection and exact removal passed.".into())
        }
        _ => Ok(HELP.into()),
    }
}
