use alloc::{format, string::String};
use core::fmt::Write as _;

pub const MARKER: u32 = 0x5743_5347;
pub const UNSIGNED: &str = "trust-unsigned.exe";
pub const SIGNED: &str = "trust-signed.exe";
pub const INSTALLED: &str = "trust-cab-probe.exe";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fixture {
    Missing,
    Unsigned,
    Signed,
}

impl Fixture {
    pub fn file(self) -> &'static str {
        match self {
            Self::Missing => "trust-absent.dll",
            Self::Unsigned => "trust-unsigned.dll",
            Self::Signed => "trust-signed.dll",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Case {
    pub id: &'static str,
    pub exe: &'static str,
    pub fixture: Option<Fixture>,
}

pub const CASES: [Case; 9] = [
    Case {
        id: "unsigned-exe",
        exe: UNSIGNED,
        fixture: None,
    },
    Case {
        id: "unsigned-loader-missing-dll",
        exe: UNSIGNED,
        fixture: Some(Fixture::Missing),
    },
    Case {
        id: "unsigned-loader-unsigned-dll",
        exe: UNSIGNED,
        fixture: Some(Fixture::Unsigned),
    },
    Case {
        id: "unsigned-loader-signed-dll",
        exe: UNSIGNED,
        fixture: Some(Fixture::Signed),
    },
    Case {
        id: "signed-exe",
        exe: SIGNED,
        fixture: None,
    },
    Case {
        id: "signed-loader-missing-dll",
        exe: SIGNED,
        fixture: Some(Fixture::Missing),
    },
    Case {
        id: "signed-loader-unsigned-dll",
        exe: SIGNED,
        fixture: Some(Fixture::Unsigned),
    },
    Case {
        id: "signed-loader-signed-dll",
        exe: SIGNED,
        fixture: Some(Fixture::Signed),
    },
    Case {
        id: "installed-cab-exe",
        exe: INSTALLED,
        fixture: None,
    },
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub trust: Option<u32>,
    pub trust_error: Option<u32>,
    pub load_error: Option<u32>,
    pub marker: Option<u32>,
    pub marker_error: Option<u32>,
    pub missing_export_error: Option<u32>,
    pub free_error: Option<u32>,
}

fn fields(obs: &Observation) -> [Option<u32>; 7] {
    [
        obs.trust,
        obs.trust_error,
        obs.load_error,
        obs.marker,
        obs.marker_error,
        obs.missing_export_error,
        obs.free_error,
    ]
}

impl Observation {
    pub fn encode(&self, case: &str) -> String {
        let mut output = format!("wince-trust-v1 {case}");
        for value in fields(self) {
            let _ = write!(output, " {}", number(value));
        }
        output.push('\n');
        output
    }

    pub fn decode(text: &str, case: &str) -> Option<Self> {
        let mut parts = text.strip_suffix('\n')?.split(' ');
        if parts.next()? != "wince-trust-v1" || parts.next()? != case {
            return None;
        }
        let mut next = || match parts.next()? {
            "null" => Some(None),
            number => number.parse().ok().map(Some),
        };
        let observed = Self {
            trust: next()?,
            trust_error: next()?,
            load_error: next()?,
            marker: next()?,
            marker_error: next()?,
            missing_export_error: next()?,
            free_error: next()?,
        };
        (parts.next().is_none() && observed.trust.is_some() != observed.trust_error.is_some())
            .then_some(observed)
    }

    #[cfg(not(test))]
    pub fn text(&self) -> String {
        let hex = |value: Option<u32>| value.map_or_else(|| "-".into(), |n| format!("{n:#010x}"));
        format!(
            "trust {} (error {}); LoadLibraryW error {}; marker {}; marker lookup error {}; missing-export error {}; FreeLibrary error {}",
            number(self.trust),
            hex(self.trust_error),
            hex(self.load_error),
            hex(self.marker),
            hex(self.marker_error),
            hex(self.missing_export_error),
            hex(self.free_error),
        )
    }

    pub fn json(&self) -> String {
        let mut json = String::from("{");
        let labels = [
            "ce_get_current_trust",
            "trust_error",
            "load_error",
            "marker",
            "marker_error",
            "missing_export_error",
            "free_error",
        ];
        for (index, (label, value)) in labels.into_iter().zip(fields(self)).enumerate() {
            if index != 0 {
                json.push(',');
            }
            let _ = write!(json, "\"{label}\":{}", number(value));
        }
        json.push('}');
        json
    }
}

pub fn assess(
    fixture: Option<Fixture>,
    state: &str,
    exit: Option<u32>,
    cleaned: bool,
    start: Option<&Observation>,
    result: Option<&Observation>,
) -> (&'static str, &'static str) {
    match (state, exit, start, result) {
        ("spawn_failed", _, _, _) => (
            "unexpected_failure",
            "CreateProcess failed; authorization cause undetermined",
        ),
        ("exited", Some(0), Some(start), Some(obs))
            if cleaned && start.trust == obs.trust && start.trust_error == obs.trust_error =>
        {
            classify(fixture, obs)
        }
        ("exited", Some(code), _, _) if code != 0 => ("unexpected_failure", "child exited nonzero"),
        _ => (
            "incomplete",
            "wait, cleanup, or matching child result did not complete",
        ),
    }
}

fn classify(fixture: Option<Fixture>, obs: &Observation) -> (&'static str, &'static str) {
    match (fixture, obs.load_error) {
        (None, _) => ("observed", "process executed"),
        (Some(Fixture::Missing), Some(2 | 3 | 126)) => (
            "expected_failure",
            "missing DLL control returned a file/module-not-found error",
        ),
        (Some(Fixture::Missing), _) => (
            "unexpected_failure",
            "missing DLL did not return a file/module-not-found error",
        ),
        (Some(_), Some(_)) => (
            "unexpected_failure",
            "known DLL failed to load; cause undetermined",
        ),
        (Some(_), None)
            if obs.marker == Some(MARKER)
                && obs.marker_error.is_none()
                && obs.missing_export_error.is_some()
                && obs.free_error.is_none() =>
        {
            (
                "observed",
                "DLL loaded, marker matched, missing export rejected and DLL released",
            )
        }
        (Some(_), None) => (
            "unexpected_failure",
            "DLL export, marker, or release check failed",
        ),
    }
}

pub fn number(value: Option<u32>) -> String {
    value.map_or_else(|| "null".into(), |value| format!("{value}"))
}

pub fn json_string(text: &str) -> String {
    let mut output = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            c if c <= '\u{1f}' => {
                let _ = write!(output, "\\u{:04x}", c as u32);
            }
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_stale_wrong_case_truncated_or_malformed_result() {
        let observed = Observation {
            trust: Some(2),
            marker: Some(MARKER),
            missing_export_error: Some(0),
            ..Observation::default()
        };
        let wire = observed.encode(CASES[7].id);
        assert_eq!(Observation::decode(&wire, CASES[7].id), Some(observed));
        assert!(Observation::decode(&wire, CASES[6].id).is_none());
        assert!(Observation::decode(wire.trim_end(), CASES[7].id).is_none());
        assert!(Observation::decode(&wire.replace(" 2 ", " null "), CASES[7].id).is_none());
    }

    #[test]
    fn distinguishes_controls_policy_observations_and_probe_failures() {
        let mut obs = Observation {
            trust: Some(2),
            load_error: Some(126),
            ..Observation::default()
        };
        assert_eq!(classify(Some(Fixture::Missing), &obs).0, "expected_failure");
        assert_eq!(
            classify(Some(Fixture::Signed), &obs).0,
            "unexpected_failure"
        );
        obs.load_error = Some(5);
        assert_eq!(
            classify(Some(Fixture::Missing), &obs).0,
            "unexpected_failure"
        );
        obs.load_error = None;
        assert_eq!(classify(None, &obs).0, "observed");
        obs.marker = Some(MARKER);
        obs.missing_export_error = Some(87);
        assert_eq!(classify(Some(Fixture::Unsigned), &obs).0, "observed");
        obs.free_error = Some(6);
        assert_eq!(
            classify(Some(Fixture::Unsigned), &obs).0,
            "unexpected_failure"
        );
    }

    #[test]
    fn only_a_matching_result_and_confirmed_exit_can_complete() {
        let start = Observation {
            trust: Some(2),
            ..Observation::default()
        };
        let other = Observation {
            trust: Some(1),
            ..Observation::default()
        };
        let classify = |state, exit, cleaned, result| {
            assess(None, state, exit, cleaned, Some(&start), result).0
        };
        assert_eq!(classify("exited", Some(0), true, Some(&start)), "observed");
        assert_eq!(
            classify("exited", Some(0), true, Some(&other)),
            "incomplete"
        );
        assert_eq!(classify("exited", Some(0), true, None), "incomplete");
        assert_eq!(
            classify("exited", Some(0), false, Some(&start)),
            "incomplete"
        );
        assert_eq!(
            classify("timed_out", Some(0), true, Some(&start)),
            "incomplete"
        );
        assert_eq!(
            classify("exited", Some(5), true, Some(&start)),
            "unexpected_failure"
        );
        assert!(start.json().contains(r#""ce_get_current_trust":2"#));
    }

    #[test]
    fn escapes_ce_paths_and_control_characters_in_json() {
        assert_eq!(
            json_string("a\\b\"\r\n\0é"),
            r#""a\\b\"\u000d\u000a\u0000é""#
        );
        assert!(CASES.iter().all(|case| {
            !case.exe.is_empty()
                && case
                    .fixture
                    .is_none_or(|fixture| fixture.file().ends_with(".dll"))
        }));
    }
}
