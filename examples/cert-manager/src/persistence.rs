use alloc::{format, string::String};
use core::{fmt::Display, ptr::null_mut};
use wince::certificates::{Access, CertStore};
use wince::ffi::WideCString;
use wince::fs::{self, File};
use wince::io::{Error, ErrorKind, Write as _};
use wince::path::{Path, PathBuf};
use wince::time::SystemTime;
use wince_sys::coredll::{GetTickCount, RegCloseKey, RegOpenKeyExW, RegQueryValueExW};
use wince_sys::types::HANDLE;

use crate::csp_xml::{Request, STORE, document, thumbprint};
use crate::{Result, confirm_change, csp, open, read_der, trust};

struct Trace {
    path: PathBuf,
    file: File,
}

impl Trace {
    fn new(bundle: &Path, mode: &str) -> Result<Self> {
        let directory = bundle.join("PersistenceReports");
        fs::create_dir_all(&directory)?;
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok();
        // SAFETY: this API reads the tick counter without any pointers.
        let tick = unsafe { GetTickCount() };
        let seconds = timestamp.map_or(0, |time| time.as_secs());
        for attempt in 0..100 {
            let path = directory.join(format!("{seconds:010}-{tick:08x}-{attempt:02}-{mode}.txt"));
            match File::create_new(&path) {
                Ok(file) => {
                    let mut trace = Self { path, file };
                    trace.line(format_args!(
                        "mode={mode} utc_unix={seconds} tick_ms={tick}"
                    ))?;
                    return Ok(trace);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
        }
        Err(Error::from(ErrorKind::AlreadyExists).into())
    }

    fn line(&mut self, message: impl Display) -> Result<()> {
        writeln!(self.file, "{message}")?;
        self.file.sync_all()?;
        Ok(())
    }

    fn step<T, E: Display>(
        &mut self,
        label: &str,
        result: core::result::Result<T, E>,
    ) -> Result<Option<T>> {
        match result {
            Ok(value) => {
                self.line(format_args!("{label}: OK"))?;
                Ok(Some(value))
            }
            Err(error) => {
                self.line(format_args!("{label}: ERROR {error}"))?;
                Ok(None)
            }
        }
    }
}

fn present(
    trace: &mut Trace,
    label: &str,
    store: &mut CertStore,
    der: &[u8],
) -> Result<Option<bool>> {
    let found = trace.step(label, store.contains_der(der))?;
    if let Some(found) = found {
        trace.line(format_args!("{label}: exact_der_match={found}"))?;
    }
    Ok(found)
}

fn snapshot(trace: &mut Trace, phase: &str, name: &str, der: &[u8]) -> Result<Option<bool>> {
    trace.line(format_args!("{phase} {name:?} open_flags=0x0002c000"))?;
    let Some(mut store) = trace.step(
        "CertOpenStore read-only",
        open("machine", name, Access::ReadOnly),
    )?
    else {
        return Ok(None);
    };
    let found = present(trace, phase, &mut store, der)?;
    trace.step("CertCloseStore", store.close())?;
    Ok(found)
}

fn registry(trace: &mut Trace, phase: &str, name: &str, hash: &[u8; 20]) -> Result<()> {
    let key = format!(
        r"Comm\Security\SystemCertificates\{name}\Certificates\{}",
        thumbprint(hash)
    );
    let path = WideCString::new(&key).unwrap();
    let mut handle = null_mut();
    // SAFETY: the predefined HKLM root is borrowed. The terminated key name
    // and writable output slot are valid. CE reserves both flag arguments.
    let open =
        unsafe { RegOpenKeyExW(0x80000002usize as HANDLE, path.as_ptr(), 0, 0, &mut handle) };
    let observed = if open == 0 && !handle.is_null() {
        let name = WideCString::new("Blob").unwrap();
        let (mut value_type, mut size) = (0, 0);
        // SAFETY: this only queries metadata, without providing a data buffer.
        let status = unsafe {
            RegQueryValueExW(
                handle,
                name.as_ptr(),
                null_mut(),
                &mut value_type,
                null_mut(),
                &mut size,
            )
        };
        // SAFETY: successful opening transferred one owned key handle.
        let close = unsafe { RegCloseKey(handle) };
        format!(
            "Blob.status={:#010x} type={value_type} bytes={size} RegCloseKey={:#010x}",
            status as u32, close as u32
        )
    } else {
        "no valid key handle".into()
    };
    trace.line(format_args!(
        "{phase} HKLM\\{key} RegOpenKeyExW={:#010x} {observed}",
        open as u32
    ))
}

fn registry_if_known(
    trace: &mut Trace,
    phase: &str,
    name: &str,
    hash: Option<&[u8; 20]>,
) -> Result<()> {
    if let Some(hash) = hash {
        registry(trace, phase, name, hash)?;
    }
    Ok(())
}

fn access_state(trace: &mut Trace, store: &mut CertStore, stage: &str, der: &[u8]) -> Result<()> {
    use wince_sys::crypt::CERT_ACCESS_STATE_WRITE_PERSIST_FLAG;
    let label = format!("{stage} CERT_ACCESS_STATE_PROP_ID");
    if let Some(Some(state)) = trace.step(&label, store.access_state_der(der))? {
        trace.line(format_args!(
            "{label}: flags={state:#010x} write_persist={}",
            state & CERT_ACCESS_STATE_WRITE_PERSIST_FLAG != 0
        ))?;
    }
    Ok(())
}

fn crypto_trial(
    trace: &mut Trace,
    remove: bool,
    der: &[u8],
    hash: Option<&[u8; 20]>,
) -> Result<()> {
    let initial = snapshot(trace, "before", STORE, der)?;
    if initial != Some(remove) {
        return trace
            .line("Skipped write: baseline differs from selected operation or could not be read.");
    }
    let consent = if remove {
        confirm_change("Remove", "from", "machine", STORE, der)
    } else {
        confirm_change("Import", "into", "machine", STORE, der)
    };
    if trace.step("Confirm test write", consent)? != Some(true) {
        return trace.line("Skipped write: no confirmation.");
    }
    trace.line("CertOpenStore read-write open_flags=0x00024000")?;
    let Some(mut store) = trace.step(
        "CertOpenStore read-write",
        open("machine", STORE, Access::ReadWrite),
    )?
    else {
        return Ok(());
    };
    let before = present(trace, "before_mutation_on_write_handle", &mut store, der)?;
    if before == Some(remove) {
        let changed = if remove {
            trace.step("CertDeleteCertificateFromStore", store.remove_der(der))? == Some(true)
        } else {
            trace
                .step(
                    "CertAddEncodedCertificateToStore ADD_NEW",
                    store.add_der(der),
                )?
                .is_some()
        };
        if present(trace, "before_commit_on_write_handle", &mut store, der)? == Some(true) {
            access_state(trace, &mut store, "before_commit", der)?;
        }
        registry_if_known(trace, "before_commit", STORE, hash)?;
        if changed {
            trace.step(
                "CertControlStore COMMIT flags=0 parameter=NULL",
                store.commit(),
            )?;
        } else {
            trace.line("Commit skipped: mutation returned no change.")?;
        }
        if present(trace, "after_commit_on_write_handle", &mut store, der)? == Some(true) {
            access_state(trace, &mut store, "after_commit", der)?;
        }
        registry_if_known(trace, "after_commit", STORE, hash)?;
    } else {
        trace.line("Skipped mutation: write handle membership differs from the baseline.")?;
    }
    trace.step("CertCloseStore write handle", store.close())?;
    snapshot(trace, "after_close_and_reopen", STORE, der)?;
    registry_if_known(trace, "after_close_and_reopen", STORE, hash)
}

fn csp_request(
    trace: &mut Trace,
    label: &str,
    hash: &[u8; 20],
    request: Request<'_>,
) -> Result<()> {
    trace.line(format_args!(
        "{label}: DMProcessConfigXML CFGFLAG_PROCESS=1 request_thumbprint={}",
        thumbprint(hash)
    ))?;
    if let Some(response) = trace.step(label, csp::process(&document(hash, request)))? {
        trace.line(format_args!(
            "{label}: HRESULT={:#010x} GetLastError(informational)={:#010x} response_truncated={}",
            response.hresult as u32, response.last_error, response.truncated
        ))?;
        trace.line(format_args!(
            "--- response begin ---\n{}\n--- response end ---",
            response.text.as_deref().unwrap_or("(null)")
        ))?;
    }
    Ok(())
}

fn csp_trial(trace: &mut Trace, remove: bool, der: &[u8], hash: &[u8; 20]) -> Result<()> {
    let initial = snapshot(trace, "before_csp_write", STORE, der)?;
    if initial != Some(remove) {
        return trace.line(
            "Skipped CSP write: baseline differs from selected operation or could not be read.",
        );
    }
    let consent = if remove {
        confirm_change(
            "Remove through CertificateStore CSP",
            "from",
            "machine",
            STORE,
            der,
        )
    } else {
        confirm_change(
            "Install through CertificateStore CSP",
            "into",
            "machine",
            STORE,
            der,
        )
    };
    if trace.step("Confirm CSP write", consent)? != Some(true) {
        return trace.line("Skipped CSP write: no confirmation.");
    }
    csp_request(
        trace,
        "CSP write",
        hash,
        if remove {
            Request::Remove
        } else {
            Request::Install(der)
        },
    )?;
    snapshot(trace, "after_csp_write", STORE, der)?;
    registry(trace, "after_csp_write", STORE, hash)?;
    csp_request(trace, "CSP query after write", hash, Request::Query)
}

pub fn run(mode: &str) -> Result<String> {
    let exe = wince::env::current_exe()?;
    let bundle = exe.parent().ok_or(Error::from(ErrorKind::InvalidInput))?;
    let mut trace = Trace::new(bundle, mode)?;
    trace.line(trust())?;
    let outcome = run_inner(&mut trace, bundle, mode);
    trace.step("Workflow finished", outcome)?;
    Ok(format!(
        "Persistence probe {mode}\n\nReport saved to\n{}",
        trace.path.display()
    ))
}

fn run_inner(trace: &mut Trace, bundle: &Path, mode: &str) -> Result<()> {
    let path = bundle.join("wince-development.der");
    let leaf = read_der(path.to_str().ok_or(Error::from(ErrorKind::InvalidInput))?)?;
    if leaf.len() > 16 * 1024 {
        return Err(Error::from(ErrorKind::InvalidInput).into());
    }
    let hash = trace.step("CryptHashCertificate leaf", csp::sha1(&leaf))?;
    if let Some(hash) = &hash {
        trace.line(format_args!(
            "Development leaf SHA-1 thumbprint={}",
            thumbprint(hash)
        ))?;
    }
    let root = bundle.join("root-control.der");
    if let Some(ca) = trace.step(
        "Read ROOT control public DER",
        read_der(root.to_str().ok_or(Error::from(ErrorKind::InvalidInput))?),
    )? {
        snapshot(trace, "root_control", "ROOT", &ca)?;
        if let Some(root_hash) = trace.step("CryptHashCertificate ROOT control", csp::sha1(&ca))? {
            registry(trace, "root_control", "ROOT", &root_hash)?;
        }
    }
    registry_if_known(trace, "initial", STORE, hash.as_ref())?;
    match mode {
        "baseline" | "after-commit-reset" | "after-csp-reset" | "csp-query" => {
            snapshot(trace, mode, STORE, &leaf)?;
            if matches!(mode, "csp-query" | "after-commit-reset" | "after-csp-reset")
                && let Some(hash) = &hash
            {
                csp_request(trace, "CSP query", hash, Request::Query)?;
            }
        }
        "commit" | "crypto-remove" => {
            crypto_trial(trace, mode == "crypto-remove", &leaf, hash.as_ref())?
        }
        "csp-install" | "csp-remove" => {
            let hash = hash.as_ref().ok_or(Error::from(ErrorKind::Unsupported))?;
            csp_trial(trace, mode == "csp-remove", &leaf, hash)?;
        }
        _ => return Err(Error::from(ErrorKind::InvalidInput).into()),
    }
    Ok(())
}
