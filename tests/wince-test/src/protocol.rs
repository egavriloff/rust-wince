use alloc::{format, string::String};
use core::fmt::Write;

pub const MAX_RECORD: usize = 1024;
pub const KILLED: u32 = 124;
pub const REJECTED: u32 = 64;
pub const IO_ERROR: u32 = 74;

pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\0'..='\x1f' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Attempt<'a> {
    pub run: &'a str,
    pub number: u32,
    pub id: &'a str,
}

impl<'a> Attempt<'a> {
    pub fn parse(command: &'a str) -> Option<Self> {
        let mut words = command.split(' ');
        let ["--child", run, number, id] = core::array::from_fn(|_| words.next().unwrap_or(""))
        else {
            return None;
        };
        let number = number.parse::<u32>().ok()?;
        if number == 0
            || run.len() != 8
            || !run.bytes().all(|c| c.is_ascii_hexdigit())
            || id.is_empty()
            || id.len() > 80
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.')
            || words.next().is_some()
        {
            return None;
        }
        Some(Self { run, number, id })
    }

    pub fn header(self) -> String {
        format!("1 {} {} {}\n", self.run, self.number, self.id)
    }
}

#[derive(Debug)]
pub struct Evidence<'a> {
    pub ready: bool,
    pub record: &'static str,
    pub diagnostic: &'a str,
    pub os_error: Option<u32>,
}

pub fn decode<'a>(attempt: Attempt<'_>, data: &'a [u8]) -> Evidence<'a> {
    let mut evidence = Evidence {
        ready: false,
        record: if data.is_empty() {
            "missing"
        } else {
            "malformed"
        },
        diagnostic: "",
        os_error: None,
    };
    let Some(body) = data.strip_prefix(attempt.header().as_bytes()) else {
        return evidence;
    };
    evidence.ready = true;
    if body.is_empty() {
        evidence.record = "missing";
        return evidence;
    }
    if data.len() > MAX_RECORD {
        return evidence;
    }
    let Some(line) = core::str::from_utf8(body)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
    else {
        return evidence;
    };
    if line.contains(['\r', '\n', '\0']) {
        return evidence;
    }
    let mut fields = line.splitn(3, ' ');
    let (Some(kind), Some(code), Some(message)) = (fields.next(), fields.next(), fields.next())
    else {
        return evidence;
    };
    if code != "-" {
        let Ok(value) = code.parse() else {
            return evidence;
        };
        evidence.os_error = Some(value);
    }
    evidence.diagnostic = message;
    evidence.record = match kind {
        "pass" if code == "-" => "pass",
        "fail" => "fail",
        "crash" if evidence.os_error.is_some() && !message.is_empty() => "crash",
        "panic" if !message.is_empty() => "panic",
        "skip" if !message.is_empty() => "skip",
        "infrastructure_error" => "infrastructure_error",
        _ => "malformed",
    };
    evidence
}

impl Evidence<'_> {
    pub fn outcome(&self, exit: Option<u32>) -> &'static str {
        match (self.record, exit) {
            ("pass", Some(0)) => "pass",
            ("fail", Some(1)) => "fail",
            ("panic", Some(101)) => "panic",
            ("crash", Some(code)) if self.os_error == Some(code) => "crash",
            ("skip", Some(77)) => "skip",
            (_, Some(IO_ERROR)) | ("infrastructure_error", _) | (_, None) => "infrastructure_error",
            // CE gives us a DWORD, not an exception record. Even an apparent
            // access violation code can be an ordinary user-supplied exit.
            _ => "abnormal_exit",
        }
    }
}

/// A signalled handle is the only confirmation of death. A kill request,
/// successful or otherwise, always requires a second, bounded wait.
pub trait Process {
    fn wait(&self, ms: u32) -> Result<bool, u32>;
    fn terminate(&self) -> Result<(), u32>;
    fn exit(&self) -> Result<u32, u32>;
}

#[derive(Default, Debug)]
pub struct Status {
    pub timed_out: bool,
    pub dead: bool,
    pub killed: bool,
    pub exit: Option<u32>,
    pub wait_error: Option<u32>,
    pub kill_error: Option<u32>,
    pub reap_error: Option<u32>,
    pub exit_error: Option<u32>,
}

pub fn supervise(child: &impl Process, ms: u32) -> Status {
    let mut s = Status::default();
    match child
        .wait(ms)
        .and_then(|done| if done { Ok(true) } else { child.wait(0) })
    {
        Ok(true) => s.dead = true,
        Ok(false) => s.timed_out = true,
        Err(e) => s.wait_error = Some(e),
    }
    if !s.dead {
        match child.terminate() {
            Ok(()) => s.killed = true,
            Err(e) => s.kill_error = Some(e),
        }
        match child.wait(3000) {
            Ok(done) => s.dead = done,
            Err(e) => s.reap_error = Some(e),
        }
    }
    if s.dead {
        match child.exit() {
            Ok(exit) => s.exit = Some(exit),
            Err(e) => s.exit_error = Some(e),
        }
    }
    s
}

pub fn write_event(
    mut bytes: &[u8],
    mut write: impl FnMut(&[u8]) -> Result<usize, u32>,
    sync: impl FnOnce() -> Result<(), u32>,
) -> Result<(), u32> {
    while !bytes.is_empty() {
        let n = write(bytes)?;
        if n == 0 || n > bytes.len() {
            return Err(wince_sys::coredll::ERROR_INVALID_PARAMETER);
        }
        bytes = &bytes[n..];
    }
    sync()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque};
    const CASE: Attempt = Attempt {
        run: "abc00001",
        number: 3,
        id: "io.copy.v1",
    };

    #[test]
    fn child_command_rejects_bad_tokens_and_duplicates() {
        assert_eq!(
            Attempt::parse("--child abc00001 3 io.copy.v1").unwrap().id,
            CASE.id
        );
        for bad in [
            "--child",
            "--child abc00001 0 a",
            "--child abc00001 1 a b",
            "--child ..\\xxxxx 1 a",
            "--child abc00001 1 \\x",
            "--child abc00001 1",
        ] {
            assert!(Attempt::parse(bad).is_none());
        }
    }

    #[test]
    fn only_complete_matching_success_passes() {
        let good = format!("{}pass - \n", CASE.header());
        for len in 0..good.len() {
            assert_ne!(
                decode(CASE, &good.as_bytes()[..len]).outcome(Some(0)),
                "pass"
            )
        }
        assert_eq!(decode(CASE, good.as_bytes()).outcome(Some(0)), "pass");
        for bad in [
            good.replace("abc", "def"),
            good.replace(" 3 ", " 4 "),
            good.replace("copy", "seek"),
            good.repeat(2),
            good.replace("1 abc", "2 abc"),
        ] {
            assert_eq!(
                decode(CASE, bad.as_bytes()).outcome(Some(0)),
                "abnormal_exit"
            );
        }
        assert_eq!(
            decode(CASE, good.as_bytes()).outcome(Some(1)),
            "abnormal_exit"
        );
    }

    #[test]
    fn success_diagnostic_requires_complete_record_and_zero_exit() {
        let data = format!(
            "{}pass - UDP IP_TTL setter unsupported (10042)\n",
            CASE.header()
        );
        let evidence = decode(CASE, data.as_bytes());
        assert_eq!(evidence.diagnostic, "UDP IP_TTL setter unsupported (10042)");
        assert_eq!(evidence.outcome(Some(0)), "pass");
        assert_ne!(evidence.outcome(Some(1)), "pass");
        assert_ne!(
            decode(CASE, &data.as_bytes()[..data.len() - 1]).outcome(Some(0)),
            "pass"
        );
        let bad = data.replace("pass -", "pass 10042");
        assert_ne!(decode(CASE, bad.as_bytes()).outcome(Some(0)), "pass");
    }

    #[test]
    fn crash_requires_matching_exception() {
        let data = format!("{}crash 3221225477 unhandled exception\n", CASE.header());
        let record = decode(CASE, data.as_bytes());
        assert_eq!(record.outcome(Some(0xc0000005)), "crash");
        assert_eq!(record.outcome(Some(1)), "abnormal_exit");
    }

    #[test]
    fn requires_positive_panic_evidence() {
        let data = format!("{}panic - file.rs:1\n", CASE.header());
        assert_eq!(decode(CASE, data.as_bytes()).outcome(Some(101)), "panic");
        for code in [0, 101, 0xc0000005] {
            assert_eq!(decode(CASE, &[]).outcome(Some(code)), "abnormal_exit")
        }
    }

    #[test]
    fn escapes_json() {
        assert_eq!(quoted("a\n\0\"\\😀"), "\"a\\u000a\\u0000\\\"\\\\😀\"")
    }

    struct Fake(RefCell<VecDeque<(u32, Result<bool, u32>)>>, Result<(), u32>);
    impl Process for Fake {
        fn wait(&self, ms: u32) -> Result<bool, u32> {
            let (expected, value) = self.0.borrow_mut().pop_front().unwrap();
            assert_eq!(ms, expected);
            value
        }
        fn terminate(&self) -> Result<(), u32> {
            assert!(!self.0.borrow().is_empty());
            self.1
        }
        fn exit(&self) -> Result<u32, u32> {
            Ok(42)
        }
    }
    #[test]
    fn exit_at_deadline_is_not_killed() {
        let s = supervise(
            &Fake(
                [(1, Ok(false)), (0, Ok(true))]
                    .into_iter()
                    .collect::<VecDeque<_>>()
                    .into(),
                Ok(()),
            ),
            1,
        );
        assert!(s.dead && !s.timed_out && !s.killed && s.exit == Some(42));
    }
    #[test]
    fn failed_wait_and_kill_still_reap() {
        let s = supervise(
            &Fake(
                [(1, Err(6)), (3000, Ok(true))]
                    .into_iter()
                    .collect::<VecDeque<_>>()
                    .into(),
                Err(5),
            ),
            1,
        );
        assert!(s.dead && s.wait_error == Some(6) && s.kill_error == Some(5));
    }
    #[test]
    fn timeout_requires_confirmed_reap() {
        for result in [Ok(false), Err(6), Ok(true)] {
            let s = supervise(
                &Fake(
                    [(1, Ok(false)), (0, Ok(false)), (3000, result)]
                        .into_iter()
                        .collect::<VecDeque<_>>()
                        .into(),
                    Ok(()),
                ),
                1,
            );
            assert!(s.timed_out && s.killed);
            assert_eq!(s.dead, result == Ok(true));
            assert_eq!(s.exit.is_some(), s.dead);
        }
    }
    #[test]
    fn short_writes_and_sync_errors() {
        let mut out = Vec::new();
        assert_eq!(
            write_event(
                b"abc",
                |b| {
                    out.push(b[0]);
                    Ok(1)
                },
                || Err(112)
            ),
            Err(112)
        );
        assert_eq!(out, b"abc");
        for n in [0, 4] {
            assert!(write_event(b"abc", |_| Ok(n), || panic!()).is_err())
        }
        assert_eq!(write_event(b"abc", |_| Err(5), || panic!()), Err(5));
    }
}
