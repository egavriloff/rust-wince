use alloc::{format, string::String, vec::Vec};
use core::time::Duration;
use wince::certificates::Location;
use wince::fs::File;
use wince::io::{Error, ErrorKind, Read as _, Result};
use wince::path::Path;
use wince::process::Command;

use crate::native::{self, code};
use crate::protocol::{CASES, Case, Fixture, Observation, assess, json_string, number};
use crate::report::{RESULTS, Report, write_sync};

const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const REAP_TIMEOUT: Duration = Duration::from_secs(3);
const CAB_TIMEOUT: Duration = Duration::from_secs(120);
const INSTALLED_DIR: &str = r"\Program Files\WinceTrustCabProbe";
const RUNNER: &str = "trust-runner.exe";

pub fn owns(exe: &Path) -> bool {
    named(exe, RUNNER)
}

fn named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|filename| filename.eq_ignore_ascii_case(name))
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn valid_run_path(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|component| matches!(component, wince::path::Component::ParentDir))
        && path.parent().is_some_and(|parent| named(parent, RESULTS))
        && path.file_name().is_some_and(|name| {
            let mut pieces = name.split('-');
            matches!((pieces.next(), pieces.next(), pieces.next(), pieces.next()),
                (Some(utc), Some(tick), Some(attempt), None)
                    if utc.len() >= 10 && utc.bytes().all(|b| b.is_ascii_digit())
                    && tick.len() == 8 && tick.bytes().all(|b| b.is_ascii_hexdigit())
                    && attempt.len() == 2 && attempt.bytes().all(|b| b.is_ascii_digit()))
        })
}

pub fn worker(exe: &Path, id: &str, directory: &Path) -> Result<()> {
    let case = CASES
        .iter()
        .find(|case| case.id == id)
        .ok_or(ErrorKind::InvalidInput)?;
    if !named(exe, case.exe)
        || !valid_run_path(directory)
        || read_limited(&directory.join(format!("{id}.request")), 128)? != id.as_bytes()
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut obs = native::trust();
    write_sync(
        &directory.join(format!("{id}.started")),
        obs.encode(id).as_bytes(),
    )?;
    if let Some(fixture) = case.fixture {
        let path = exe
            .parent()
            .ok_or(ErrorKind::InvalidInput)?
            .join(fixture.file());
        let present = path.try_exists()?;
        if present == (fixture == Fixture::Missing) {
            return Err(ErrorKind::InvalidData.into());
        }
        let wide = native::wide(&path)?;
        // SAFETY: cases select only the fixed sibling fixtures; the missing
        // filename was verified absent and its exports are never called.
        unsafe { native::probe(&wide, present, &mut obs) };
    }
    write_sync(
        &directory.join(format!("{id}.result")),
        obs.encode(id).as_bytes(),
    )
}

#[derive(Default)]
struct Process {
    state: &'static str,
    pid: Option<u32>,
    exit: Option<u32>,
    spawn: Option<Error>,
    wait: Option<Error>,
    kill: Option<Error>,
    reap: Option<Error>,
    close: Option<Error>,
    cleaned: bool,
}

impl Process {
    fn run(command: &mut Command, timeout: Duration, terminate: bool) -> Self {
        let mut result = Self::default();
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                // InvalidData can also mean CE created a child without a usable handle.
                result.cleaned = error.kind() != ErrorKind::InvalidData;
                result.state = "spawn_failed";
                result.spawn = Some(error);
                return result;
            }
        };
        result.pid = Some(child.id());
        match child.wait_timeout(timeout) {
            Ok(Some(exit)) => {
                result.exit = Some(exit.into_raw());
                result.state = "exited";
            }
            Ok(None) => result.state = "timed_out",
            Err(error) => {
                result.state = "wait_failed";
                result.wait = Some(error);
            }
        }
        if result.exit.is_none() && terminate {
            result.kill = child.kill().err();
            match child.wait_timeout(REAP_TIMEOUT) {
                Ok(Some(exit)) => result.exit = Some(exit.into_raw()),
                Ok(None) => {}
                Err(error) => result.reap = Some(error),
            }
        }
        result.close = child.close().err();
        result.cleaned = result.exit.is_some() && result.close.is_none();
        result
    }

    fn json(&self) -> String {
        let error = |e: &Option<Error>| {
            e.as_ref().map_or_else(
                || "null".into(),
                |e| {
                    format!(
                        "{{\"message\":{},\"native_code\":{}}}",
                        json_string(&format!("{e}")),
                        number(code(e))
                    )
                },
            )
        };
        format!(
            "{{\"state\":\"{}\",\"pid\":{},\"exit_code\":{},\"cleanup_confirmed\":{},\"spawn_error\":{},\"wait_error\":{},\"kill_error\":{},\"reap_error\":{},\"close_error\":{}}}",
            self.state,
            number(self.pid),
            number(self.exit),
            self.cleaned,
            error(&self.spawn),
            error(&self.wait),
            error(&self.kill),
            error(&self.reap),
            error(&self.close)
        )
    }
}

fn read_observation(dir: &Path, id: &str, suffix: &str) -> Result<Observation> {
    let data = read_limited(&dir.join(format!("{id}.{suffix}")), 256)?;
    let wire = core::str::from_utf8(&data).map_err(|_| ErrorKind::InvalidData)?;
    Observation::decode(wire, id).ok_or(ErrorKind::InvalidData.into())
}

fn check_probe(report: &mut Report, directory: &Path, case: &Case) -> Result<(&'static str, bool)> {
    let path = directory.join(case.exe);
    report.record(
        "start",
        case.id,
        &format!(
            "\"exe\":{},\"dll\":{},\"wait_ms\":{}",
            json_string(&format!("{path}")),
            case.fixture
                .map_or_else(|| "null".into(), |fixture| json_string(fixture.file())),
            PROBE_TIMEOUT.as_millis()
        ),
        &format!("{path}; waiting up to 20 seconds after launch"),
    )?;
    write_sync(
        &report.dir.join(format!("{}.request", case.id)),
        case.id.as_bytes(),
    )?;
    let process = Process::run(
        Command::new(path.as_os_str())
            .arg("--trust-worker")
            .arg(case.id)
            .arg(report.dir.as_os_str()),
        PROBE_TIMEOUT,
        true,
    );
    let began = read_observation(&report.dir, case.id, "started");
    let received = read_observation(&report.dir, case.id, "result");
    let (state, detail) = assess(
        case.fixture,
        process.state,
        process.exit,
        process.cleaned,
        began.as_ref().ok(),
        received.as_ref().ok(),
    );
    let evidence = |result: &Result<Observation>| match result {
        Ok(obs) => obs.json(),
        Err(error) => format!(
            "{{\"read_error\":{},\"native_code\":{}}}",
            json_string(&format!("{error}")),
            number(code(error))
        ),
    };
    let process_json = process.json();
    let started = evidence(&began);
    let result = evidence(&received);
    let readable = |result: &Result<Observation>| match result {
        Ok(obs) => obs.text(),
        Err(error) => format!("{error}"),
    };
    report.record("result", case.id, &format!("\"outcome\":\"{state}\",\"detail\":{},\"process\":{process_json},\"started\":{started},\"child\":{result}", json_string(detail)),
        &format!("{state}: {detail}\n  process {process_json}\n  child start {}\n  child result {}", readable(&began), readable(&received)))?;
    Ok((state, process.cleaned))
}

fn capture_state(report: &mut Report, bundle: &Path) -> Result<()> {
    let (json, text) = native::ce_version();
    report.record("device", "version", &json, &text)?;
    let obs = native::trust();
    report.record(
        "device",
        "supervisor_trust",
        &format!("\"observation\":{}", obs.json()),
        &obs.text(),
    )?;
    let (json, text) = native::policy();
    report.record("policy", r"HKLM\Security\Policies\Policies", &json, &text)?;
    let read = |file| read_limited(&bundle.join(file), 64 * 1024);
    let ca = read("wince-development-ca.der");
    let leaf = read("wince-development.der");
    for (name, data) in [("ca_der", &ca), ("leaf_der", &leaf)] {
        if let Err(error) = data {
            report.record(
                "certificate_input",
                name,
                &format!(
                    "\"error\":{},\"native_code\":{}",
                    json_string(&format!("{error}")),
                    number(code(error))
                ),
                &format!("{error}"),
            )?;
        }
    }
    for location in [Location::CurrentUser, Location::LocalMachine] {
        let (json, text) = native::store_names(location);
        report.record("store_names", &format!("{location}"), &json, &text)?;
        for name in [
            "ROOT",
            "Unprivileged Execution Trust Authorities",
            "Privileged Execution Trust Authorities",
            "SPC",
        ] {
            let (json, text) =
                native::store(location, name, ca.as_deref().ok(), leaf.as_deref().ok());
            report.record("store", &format!("{location}/{name}"), &json, &text)?;
        }
    }
    Ok(())
}

pub fn run_all(bundle: &Path) -> Result<String> {
    let _guard = native::guard()?;
    let mut report = Report::new(bundle, "automatic")?;
    capture_state(&mut report, bundle)?;
    let mut observed = 0;
    let mut expected = 0;
    let mut failed = 0;
    let mut incomplete = 0;
    let mut cleaned = true;
    for case in &CASES[..8] {
        if !cleaned {
            incomplete += 1;
            report.record(
                "result",
                case.id,
                "\"outcome\":\"incomplete\",\"detail\":\"prior child cleanup unconfirmed\"",
                "incomplete: skipped after unconfirmed child cleanup",
            )?;
            continue;
        }
        let (state, confirmed) = check_probe(&mut report, bundle, case)?;
        cleaned = confirmed;
        match state {
            "observed" => observed += 1,
            "expected_failure" => expected += 1,
            "unexpected_failure" => failed += 1,
            _ => incomplete += 1,
        }
    }
    report.record("summary", "automatic", &format!("\"observed\":{observed},\"expected_failures\":{expected},\"unexpected_failures\":{failed},\"incomplete\":{incomplete}"),
        &format!("{observed} observed, {expected} expected failures, {failed} unexpected failures, {incomplete} incomplete"))?;
    let directory = report.finish(incomplete == 0 && cleaned)?;
    Ok(format!(
        "Observed {observed}; expected failures {expected}\nUnexpected {failed}; incomplete {incomplete}\nCABs use separate manual shortcuts.\n\nReports in {directory}"
    ))
}

fn cab_state(report: &mut Report, label: &str) -> Result<Option<bool>> {
    let directory = Path::new(INSTALLED_DIR);
    let path = directory.join(crate::protocol::INSTALLED);
    let present = path.try_exists();
    let folder = directory.try_exists();
    let state = |result: &Result<bool>| match result {
        Ok(value) => format!("{{\"present\":{value}}}"),
        Err(error) => format!(
            "{{\"present\":null,\"error\":{},\"native_code\":{}}}",
            json_string(&format!("{error}")),
            number(code(error))
        ),
    };
    let shown = format!(
        "\"exe\":{},\"file\":{},\"directory\":{}",
        json_string(&format!("{path}")),
        state(&present),
        state(&folder)
    );
    report.record("cab_state", label, &shown, &shown)?;
    Ok(match (present, folder) {
        (Ok(true), Ok(true)) => Some(true),
        (Ok(false), Ok(false)) => Some(false),
        _ => None,
    })
}

pub fn cab(bundle: &Path, variant: Option<&str>) -> Result<String> {
    let _guard = native::guard()?;
    let mode = match variant {
        Some("unsigned") => "cab-unsigned",
        Some("signed") => "cab-signed",
        None => "cab-state",
        _ => return Err(ErrorKind::InvalidInput.into()),
    };
    let mut report = Report::new(bundle, mode)?;
    let before = cab_state(&mut report, "before")?;
    if let Some(variant) = variant {
        if before != Some(false) {
            report.record("result", mode, "\"outcome\":\"incomplete\",\"detail\":\"known installation path is occupied or uncertain\"",
                "CAB was not launched. Resolve the existing test installation or check its path.")?;
            let dir = report.finish(false)?;
            return Ok(format!(
                "CAB skipped. Check the existing test installation.\n\nReports in {dir}"
            ));
        }
        let path = bundle.join(format!("trust-{variant}.cab"));
        report.record(
            "start",
            mode,
            &format!(
                "\"cab\":{},\"wait_ms\":120000",
                json_string(&format!("{path}"))
            ),
            "Waiting for interactive wceload. Use Device if prompted.",
        )?;
        let process = Process::run(
            Command::new(r"\Windows\wceload.exe")
                .args(["/delete", "0"])
                .arg(path.as_os_str()),
            CAB_TIMEOUT,
            false,
        );
        let process_json = process.json();
        report.record(
            "result",
            "wceload",
            &format!("\"process\":{process_json}"),
            &process_json,
        )?;
        let after = cab_state(&mut report, "after")?;
        let mut complete = process.state == "exited" && process.cleaned && after.is_some();
        let mut probe_state = "not run";
        if complete && after == Some(true) {
            let (state, cleaned) = check_probe(&mut report, Path::new(INSTALLED_DIR), &CASES[8])?;
            complete &= cleaned && state != "incomplete";
            probe_state = state;
        }
        let dir = report.finish(complete)?;
        return Ok(format!(
            "Installer {}. Installed file {after:?}.\nInstalled app probe {probe_state}.\nUninstall manually before the next CAB.\n\nReports in {dir}",
            process.state
        ));
    }
    let dir = report.finish(before.is_some())?;
    Ok(format!(
        "CAB file and folder state {before:?}.\n\nReports in {dir}"
    ))
}
