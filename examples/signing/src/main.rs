#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

#[cfg(not(test))]
mod devices;
#[cfg(not(test))]
mod native;
mod protocol;
#[cfg(not(test))]
mod report;
#[cfg(not(test))]
mod runner;

fn wifi_snapshot_default(name: Option<&str>, has_arguments: bool) -> bool {
    !has_arguments
        && name.is_some_and(|name| name.eq_ignore_ascii_case("WiFi-Device-Diagnostic.exe"))
}

#[test]
fn dedicated_wifi_image_starts_a_snapshot_without_a_command_tail() {
    assert!(wifi_snapshot_default(
        Some("wifi-device-diagnostic.EXE"),
        false
    ));
    assert!(!wifi_snapshot_default(
        Some("WiFi-Device-Diagnostic.exe"),
        true
    ));
    assert!(!wifi_snapshot_default(Some("signing-wince.exe"), false));
}

#[cfg(not(test))]
mod app {
    use alloc::{format, string::String, vec::Vec};
    use wince::certificates::{Access, CertStore, Location};
    use wince::ffi::WideCString;
    use wince::io::{ErrorKind, Result};
    use wince::path::Path;

    use crate::{native, protocol, runner};

    pub fn main() {
        let report = dispatch().unwrap_or_else(|error| {
            format!("Diagnostic error {error}\nCheck TrustResults for any partial report.")
        });
        if wince::text_dialog("Windows CE execution trust", &report).is_err() {
            wince::message_box(&report);
        }
    }

    fn dispatch() -> Result<String> {
        let exe = wince::env::current_exe()?;
        let args: Vec<_> = wince::env::args()?.skip(1).collect();
        if let [option, id, directory] = args.as_slice()
            && option == "--trust-worker"
        {
            let exit = match runner::worker(&exe, id, Path::new(directory)) {
                Ok(()) => 0,
                Err(error) => error.raw_os_error().filter(|code| *code != 0).unwrap_or(1),
            };
            wince::process::exit(exit);
        }
        let bundle = exe.parent().ok_or(ErrorKind::InvalidInput)?;
        if crate::wifi_snapshot_default(exe.file_name(), !args.is_empty()) {
            return crate::devices::snapshot(bundle, "NDL*", Path::new(r"\Windows\SDIO8686.dll"));
        }
        if let [operation, pattern, image] = args.as_slice()
            && operation == "devices"
        {
            return crate::devices::snapshot(bundle, pattern, Path::new(image));
        }
        if runner::owns(&exe) {
            return match args.as_slice() {
                [operation] if operation == "run-all" => runner::run_all(bundle),
                [operation, variant] if operation == "cab" => runner::cab(bundle, Some(variant)),
                [operation] if operation == "cab-state" => runner::cab(bundle, None),
                _ => Err(ErrorKind::InvalidInput.into()),
            };
        }
        if args.is_empty()
            && exe.file_name().is_some_and(|name| {
                [protocol::SIGNED, protocol::UNSIGNED]
                    .iter()
                    .any(|probe| name.eq_ignore_ascii_case(probe))
            })
        {
            wince::process::exit(1);
        }
        run(&exe, &args)
    }

    fn run(exe: &Path, args: &[String]) -> Result<String> {
        match args {
        [] => {
            if exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("trust-cab-probe.exe")) {
                Ok(trust_report(exe))
            } else {
                probe_sibling(exe, "signing-fixture.dll", true)
            }
        }
        [operation] if operation == "trust" => Ok(trust_report(exe)),
        [operation, variant] if operation == "fixture" => {
            let filename = match variant.as_str() {
                "unsigned" => "trust-unsigned.dll",
                "signed" => "trust-signed.dll",
                "absent" => "trust-absent.dll",
                _ => return Err(ErrorKind::InvalidInput.into()),
            };
            probe_sibling(exe, filename, variant != "absent")
        }
        [operation, path] if operation == "load" && path.starts_with('\\') => {
            let path = WideCString::new(path).ok_or(ErrorKind::InvalidInput)?;
            // SAFETY: the operator must supply an absolute path to the
            // SDK-built test DLL, a signed copy, or an absent test file.
            Ok(unsafe { probe(exe, &path, true) })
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

    fn probe_sibling(exe: &Path, filename: &str, call_exports: bool) -> Result<String> {
        let parent = exe.parent().ok_or(ErrorKind::InvalidInput)?;
        let path = native::wide(&parent.join(filename))?;
        // SAFETY: the documented sibling fixtures have the expected export ABI.
        Ok(unsafe { probe(exe, &path, call_exports) })
    }

    fn trust_report(exe: &Path) -> String {
        let observation = native::trust();
        let value = match observation.trust {
            Some(0) => "0 (OEM_CERTIFY_FALSE)".into(),
            Some(1) => "1 (OEM_CERTIFY_RUN)".into(),
            Some(2) => "2 (OEM_CERTIFY_TRUST)".into(),
            Some(value) => format!("{value} (unknown)"),
            None => format!("unavailable, error {:?}", observation.trust_error),
        };
        format!("{exe}\nCeGetCurrentTrust={value}\nCurrent process only")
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
        let pass =
            initially_empty && invalid.is_some() && duplicate.is_some() && found && count == 1;
        Ok(format!(
            "memory_pass={pass}\ninitially_empty={initially_empty}\ninvalid_der={invalid:?}\nduplicate={duplicate:?}\nexact_der_match={found}\ncertificates={count}"
        ))
    }

    /// The absolute path must name the known fixture or an absent control.
    unsafe fn probe(exe: &Path, path: &WideCString, call_exports: bool) -> String {
        let path_text = String::from_utf16_lossy(path.as_slice());
        let mut observation = native::trust();
        // SAFETY: the caller selects only a known fixture or an absent path.
        unsafe { native::probe(path, call_exports, &mut observation) };
        format!("{exe}\nDLL: {path_text}\n{}", observation.json())
    }
}

#[cfg(not(test))]
#[wince::main]
fn main() {
    app::main();
}
