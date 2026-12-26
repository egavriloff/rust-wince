use crate::{
    cases::{CASES, Case},
    child,
    native::{self, Os, Owned, tick},
    protocol::*,
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use wince_sys::coredll::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_INVALID_PARAMETER};

fn number(n: Option<u32>) -> String {
    n.map_or_else(|| String::from("null"), |x| x.to_string())
}

struct Journal<'a> {
    file: Owned,
    run: &'a str,
    seq: u32,
}

impl Journal<'_> {
    fn event(&mut self, kind: &str, fields: &str) -> Os<()> {
        self.seq += 1;
        let line = format!(
            "{{\"v\":1,\"seq\":{},\"run\":\"{}\",\"event\":\"{kind}\",{fields}}}\n",
            self.seq, self.run
        );
        if line.len() > 65536 {
            return Err(ERROR_INVALID_PARAMETER);
        }
        self.file.event(line.as_bytes())
    }
}

fn new_root(exe: &str) -> Os<(String, String)> {
    let seed = tick();
    for offset in 0..256 {
        let run = format!("{:08x}", seed.wrapping_add(offset));
        let root = child::directory(exe, &run);
        if root.encode_utf16().count() + 64 >= 260 {
            return Err(ERROR_INVALID_PARAMETER);
        }
        match native::create_dir(&root) {
            Ok(()) => return Ok((run, root)),
            Err(ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ERROR_ALREADY_EXISTS)
}

struct Observation {
    status: Status,
    pid: Option<u32>,
    spawn_error: Option<u32>,
    thread_error: Option<u32>,
    close_error: Option<u32>,
    read_error: Option<u32>,
    raw: Vec<u8>,
}

fn execute(exe: &str, root: &str, attempt: Attempt<'_>, ms: u32) -> Observation {
    let mut o = Observation {
        status: Status::default(),
        pid: None,
        spawn_error: None,
        thread_error: None,
        close_error: None,
        read_error: None,
        raw: Vec::new(),
    };
    let id = if attempt.id == "runner.unknown.v1" {
        "runner.unregistered.v1"
    } else {
        attempt.id
    };
    let cmd = format!("--child {} {} {id}", attempt.run, attempt.number);
    let start = tick();
    let spawned = match native::spawn(exe, &cmd) {
        Ok(child) => child,
        Err(e) => {
            o.spawn_error = Some(e);
            return o;
        }
    };
    o.pid = Some(spawned.pid);
    o.thread_error = spawned.thread_error;
    let Some(process) = spawned.child else {
        o.spawn_error = Some(wince_sys::coredll::ERROR_INVALID_HANDLE);
        return o;
    };
    o.status = supervise(&process, ms.saturating_sub(tick().wrapping_sub(start)));
    o.close_error = process.close().err();
    if o.status.dead {
        let path = child::result_path(root, attempt.number);
        match Owned::read(&path) {
            Ok(data) => {
                if !data.is_empty() && data.starts_with(attempt.header().as_bytes()) {
                    o.read_error = native::remove_file(&path).err();
                }
                o.raw = data;
            }
            Err(e) => o.read_error = Some(e),
        }
    }
    o
}

impl Observation {
    fn outcome(&self, record: &Evidence<'_>) -> &'static str {
        let s = &self.status;
        if !s.dead
            || self.thread_error.is_some()
            || self.close_error.is_some()
            || self.read_error.is_some()
            || s.wait_error.is_some()
            || s.exit_error.is_some()
        {
            "infrastructure_error"
        } else if s.timed_out {
            "timeout"
        } else {
            record.outcome(s.exit)
        }
    }

    fn cleanup(&self, case: &Case, record: &Evidence<'_>) -> &'static str {
        if self.pid.is_none() {
            return "not_started";
        }
        if !self.status.dead || self.thread_error.is_some() || self.close_error.is_some() {
            return "unconfirmed";
        }
        // Only these cases launch a secondary helper. Their normal return
        // attests to reap. Any loss of that evidence must stop scheduling.
        if case.module() == "process"
            && !matches!(record.outcome(self.status.exit), "pass" | "fail")
        {
            return "unconfirmed";
        }
        "confirmed"
    }
}

fn expected(case: &Case, o: &Observation, record: &Evidence<'_>, actual: &str) -> bool {
    if case.expected != actual {
        return false;
    }
    let s = &o.status;
    match case.id {
        "runner.hang.v1" => record.ready && s.killed && s.exit == Some(KILLED),
        "runner.unknown.v1" => {
            !record.ready && record.record == "missing" && s.exit == Some(REJECTED)
        }
        "runner.nonzero.v1" => record.ready && record.record == "missing" && s.exit == Some(42),
        "runner.wrong_exit.v1" => record.ready && record.record == "pass" && s.exit == Some(42),
        "runner.missing.v1" => record.ready && record.record == "missing" && s.exit == Some(0),
        "runner.malformed.v1" => record.ready && record.record == "malformed" && s.exit == Some(0),
        _ => true,
    }
}

fn run(
    exe: &str,
    run: &str,
    root: &str,
    selected: &[&Case],
    module: &str,
    budget: Option<u32>,
) -> Os<(String, bool)> {
    let file = Owned::create(&format!(r"{root}\test-results.jsonl"))?;
    let mut journal = Journal { file, run, seq: 0 };
    let platform = native::platform();
    let plan = selected
        .iter()
        .map(|case| quoted(case.id))
        .collect::<Vec<_>>()
        .join(",");
    let build = option_env!("WINCE_BUILD").unwrap_or("local-unidentified");
    let revision = option_env!("WINCE_REVISION").unwrap_or("unknown");
    let image = option_env!("WINCE_IMAGE").unwrap_or("unknown");
    let profile = option_env!("WINCE_PROFILE").unwrap_or("unspecified");
    journal.event("run_start",&format!(r#""build":{},"revision":{},"image":{},"rust":"1.100.1","arch":"armv5te","profile":{},"platform":{},"platform_error":{},"module":{},"plan":[{plan}]"#,
        quoted(build),quoted(revision),quoted(image),quoted(profile),quoted(platform.as_deref().unwrap_or("unknown")),number(platform.err()),quoted(module)))?;

    let mut passed = 0;
    let mut fixtures = 0;
    let mut failures = 0;
    let mut skipped = 0;
    let mut stopped = false;
    for (index, &case) in selected.iter().enumerate() {
        let attempt = Attempt {
            run,
            number: index as u32 + 1,
            id: case.id,
        };
        let ms = budget.unwrap_or(case.ms);
        let fixture = case.module() == "runner";
        let key = format!(
            r#""id":"{}","module":"{}","attempt":{},"expected":"{}","fixture":{fixture},"timeout_ms":{ms}"#,
            case.id,
            case.module(),
            attempt.number,
            case.expected
        );
        journal.event("start", &key)?;
        let start = tick();
        let o = execute(exe, root, attempt, ms);
        let elapsed = tick().wrapping_sub(start);
        let record = decode(attempt, &o.raw);
        let outcome = o.outcome(&record);
        let cleanup = o.cleanup(case, &record);
        let matched = expected(case, &o, &record, outcome) && cleanup == "confirmed";
        let s = &o.status;
        let fields = format!(
            concat!(
                r#"{key},"outcome":"{outcome}","matched":{matched},"elapsed_ms":{elapsed},"pid":{},"exit_u32":{},"ready":{},"record":"{}","diagnostic":{},"#,
                r#""timed_out":{},"terminated":{},"cleanup":"{cleanup}","errors":{{"spawn":{},"thread_close":{},"wait":{},"kill":{},"reap":{},"exit":{},"close":{},"result":{},"case":{}}}"#
            ),
            number(o.pid),
            number(s.exit),
            record.ready,
            record.record,
            quoted(record.diagnostic),
            s.timed_out,
            s.killed,
            number(o.spawn_error),
            number(o.thread_error),
            number(s.wait_error),
            number(s.kill_error),
            number(s.reap_error),
            number(s.exit_error),
            number(o.close_error),
            number(o.read_error),
            number(record.os_error),
            key = key,
            outcome = outcome,
            matched = matched,
            elapsed = elapsed,
            cleanup = cleanup
        );
        journal.event("finish", &fields)?;
        if !fixture && outcome == "skip" {
            skipped += 1
        } else if !matched {
            failures += 1
        } else if fixture {
            fixtures += 1
        } else {
            passed += 1
        }
        if cleanup == "unconfirmed" || o.read_error.is_some() {
            stopped = true;
            break;
        }
    }
    if !stopped {
        journal.event("run_end",&format!(r#""finished":{},"passed":{passed},"fixtures":{fixtures},"failures":{failures},"skipped":{skipped}"#,selected.len()))?;
    }
    journal.file.close()?;
    let state = if stopped {
        "STOPPED - check child and storage"
    } else {
        "Finished"
    };
    Ok((
        format!(
            "{state}\nSDK passed {passed}, skipped {skipped}\nSelf-checks OK {fixtures}\nUnexpected results {failures}"
        ),
        !stopped && failures == 0,
    ))
}

pub fn start(command: &str) -> Result<(String, bool), String> {
    let mut module = None;
    let mut budget = None;
    let command = if command.is_empty() {
        option_env!("WINCE_DEFAULT_ARGS").unwrap_or("")
    } else {
        command
    };
    let mut args = command.split_ascii_whitespace();
    while let Some(arg) = args.next() {
        match arg {
            "--module" if module.is_none() => module = Some(args.next().ok_or("Missing module")?),
            "--timeout-ms" if budget.is_none() => {
                budget = Some(
                    args.next()
                        .and_then(|v| v.parse().ok())
                        .filter(|n| (1..=3600000).contains(n))
                        .ok_or("Invalid timeout")?,
                )
            }
            _ => return Err(String::from("Invalid supervisor options")),
        }
    }
    let selected: Vec<_> = CASES
        .iter()
        .filter(|case| module.is_none_or(|m| m == case.module()))
        .collect();
    if selected.is_empty() {
        return Err(String::from("Unknown module"));
    }
    let exe = native::executable().map_err(|e| format!("Executable path error {e}"))?;
    let (token, root) = new_root(&exe)
        .map_err(|e| format!("Cannot create run directory beside EXE (error {e})"))?;
    let (summary, ok) = run(
        &exe,
        &token,
        &root,
        &selected,
        module.unwrap_or("*"),
        budget,
    )
    .map_err(|e| format!("Report stopped (OS error {e})\n{root}"))?;
    Ok((format!("{summary}\n{root}\\test-results.jsonl"), ok))
}
