#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

mod csp;
mod csp_xml;
mod persistence;

use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::fmt::Write as _;
use wince::certificates::{Access, CertStore, Location, system_stores};
use wince::ffi::WideCString;
use wince::fs::File;
use wince::io::{Error, ErrorKind, Read, Write as _};

type Result<T> = core::result::Result<T, Box<dyn core::error::Error>>;

const LIMIT: usize = 1024 * 1024;
const HELP: &str = "Commands\n  stores\n  diagnostics\n  create-store <user|machine> <store>\n  list <user|machine> <store> [exact.der]\n  export <user|machine> <store> <index> <new.der>\n  import <user|machine> <store> <file.der>\n  remove <user|machine> <store> <exact.der>\n  memory <file.der>\n  persistence <mode>";

#[wince::main]
fn main() {
    let result: Result<String> = (|| {
        let args: Vec<_> = wince::env::args()?.skip(1).collect();
        run(&args).map_err(|error| {
            let command = args
                .iter()
                .map(|arg| format!("{arg:?}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{command} failed\n{error}").into()
        })
    })();
    let (report, failed) = match result {
        Ok(report) => (report, false),
        Err(error) => (format!("{error}"), true),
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

fn file_error(operation: &str, path: &str, error: Error) -> Box<dyn core::error::Error> {
    format!("{operation} {path:?}: {}", diagnostic(&error)).into()
}

fn read_der(path: &str) -> Result<Vec<u8>> {
    let mut der = Vec::new();
    File::open(path)
        .map_err(|error| file_error("open DER input", path, error))?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut der)
        .map_err(|error| file_error("read DER input", path, error))?;
    if der.is_empty() || der.len() > LIMIT {
        return Err(file_error(
            "validate DER input length",
            path,
            ErrorKind::InvalidInput.into(),
        ));
    }
    Ok(der)
}

fn location(s: &str) -> Result<Location> {
    match s {
        "user" => Ok(Location::CurrentUser),
        "machine" => Ok(Location::LocalMachine),
        _ => Err(format!("Unknown store location {s:?}. Use user or machine.").into()),
    }
}

fn open(location_name: &str, store: &str, access: Access) -> Result<CertStore> {
    let store = store_name(store)?;
    Ok(CertStore::system(&store, location(location_name)?, access)?)
}

fn store_name(name: &str) -> Result<WideCString> {
    WideCString::new(name).ok_or_else(|| format!("Invalid store name {name:?}").into())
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
                let _ = writeln!(output, "  {error}");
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

fn confirm_change(
    verb: &str,
    preposition: &str,
    scope: &str,
    store: &str,
    der: &[u8],
) -> Result<bool> {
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
        "{verb} the exact input certificate {preposition} {scope}/{store}?\nSubject: {subject}\nIssuer: {issuer}"
    )).ok_or(Error::from(ErrorKind::InvalidData))?;
    let title = WideCString::new("Confirm certificate store change").unwrap();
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
        0 => Err(format!("MessageBoxW: {}", diagnostic(&Error::last_os_error())).into()),
        _ => Ok(false),
    }
}

fn run(args: &[String]) -> Result<String> {
    match args {
        [] => Ok(format!("{}\n\n{}\n\n{HELP}", trust(), stores())),
        [op, mode]
            if op == "persistence"
                && matches!(
                    mode.as_str(),
                    "baseline"
                        | "commit"
                        | "after-commit-reset"
                        | "crypto-remove"
                        | "csp-query"
                        | "csp-install"
                        | "after-csp-reset"
                        | "csp-remove"
                ) =>
        {
            persistence::run(mode)
        }
        [op] if op == "stores" => Ok(stores()),
        [op] if op == "diagnostics" => Ok(trust()),
        [op, scope, name] if op == "create-store" => {
            let location = location(scope)?;
            let store = store_name(name)?;
            CertStore::create_system(&store, location)?.close()?;
            CertStore::system(&store, location, Access::ReadOnly)?.close()?;
            Ok(format!("Created and reopened {scope}/{name}."))
        }
        [op, scope, name] | [op, scope, name, _] if op == "list" => {
            let expected = args.get(3).map(|path| read_der(path)).transpose()?;
            let mut store = open(scope, name, Access::ReadOnly)?;
            let mut output = format!("{scope}/{name}\n");
            let mut index = 0;
            let mut exact_match = false;
            store.inspect(|cert| {
                exact_match |= expected.as_deref() == Some(cert.der);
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
            if expected.is_some() {
                output = format!("Exact input DER match: {exact_match}\n{output}");
            }
            Ok(output)
        }
        [op, scope, name, index, path] if op == "export" => {
            let wanted = index
                .parse::<usize>()
                .map_err(|_| format!("Invalid certificate index {index:?}"))?;
            let mut store = open(scope, name, Access::ReadOnly)?;
            let mut index = 0;
            let mut selected = None;
            store.for_each_der(|der| {
                if index == wanted && der.len() <= LIMIT {
                    selected = Some(der.to_vec());
                }
                index += 1;
            })?;
            let selected = selected.ok_or("No exportable certificate at the requested index")?;
            let mut output = File::create_new(path.as_str())
                .map_err(|error| file_error("create DER output", path, error))?;
            // A failed write can leave an incomplete newly created file.
            output
                .write_all(&selected)
                .map_err(|error| file_error("write DER output", path, error))?;
            output
                .sync_all()
                .map_err(|error| file_error("sync DER output", path, error))?;
            Ok(format!(
                "Exported {path}\nIndex refers to the current enumeration. Verify the exported certificate on the host."
            ))
        }
        [op, scope, name, path] if op == "import" => {
            let der = read_der(path)?;
            let privileged = scope == "machine"
                && name.eq_ignore_ascii_case("Privileged Execution Trust Authorities");
            if privileged {
                if open(scope, name, Access::ReadOnly)?.contains_der(&der)? {
                    return Ok("The exact DER is already present.".into());
                }
                if !confirm_change("Import", "into", scope, name, &der)? {
                    return Ok("Cancelled.".into());
                }
            }
            let mut store = open(scope, name, Access::ReadWrite)?;
            store.add_der(&der)?;
            store.close()?;
            if privileged {
                if !open(scope, name, Access::ReadOnly)?.contains_der(&der)? {
                    return Err(
                        "Import returned success but the reopened store has no exact match.".into(),
                    );
                }
                return Ok(
                    "Imported one public DER certificate. Exact match confirmed after reopen."
                        .into(),
                );
            }
            Ok("Imported one public DER certificate.".into())
        }
        [op, scope, name, path] if op == "remove" => {
            let der = read_der(path)?;
            if !open(scope, name, Access::ReadOnly)?.contains_der(&der)? {
                return Err("No exact DER match in the existing store.".into());
            }
            if !confirm_change("Remove", "from", scope, name, &der)? {
                return Ok("Cancelled.".into());
            }
            let mut store = open(scope, name, Access::ReadWrite)?;
            if !store.remove_der(&der)? {
                return Err("No exact DER match after confirmation.".into());
            }
            store.close()?;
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
                return Err(
                    "Memory store did not pass the exact DER inspection and removal checks.".into(),
                );
            }
            memory.close()?;
            Ok("Memory certificate import, inspection and exact removal passed.".into())
        }
        _ => Ok(HELP.into()),
    }
}
