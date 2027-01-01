#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

mod network;

use alloc::{string::String, vec::Vec};
use core::fmt::{self, Debug};
use wince::fs::File;
use wince::io::{Error, ErrorKind, Result, Write};
use wince::path::Path;
use wince_tls_client::{
    ABI_VERSION, CERTIFICATE_ERROR, EXPIRED, HOSTNAME_MISMATCH, Module, Protocol, Runtime,
    UNTRUSTED_CA,
};

const STAGES: [&str; 15] = [
    "LoadLibraryW",
    "GetProcAddressW",
    "ABI version",
    "Library initialization",
    "CryptGenRandom (Microsoft Enhanced CSP)",
    "Known-answer tests",
    "Winsock startup",
    "DNS resolution",
    "TCP connection",
    "TLS handshake",
    "X.509 chain and hostname",
    "HTTPS GET",
    "HTTP response",
    "TLS close_notify",
    "FreeLibrary",
];

#[derive(Clone, Copy)]
enum Stage {
    Load,
    Resolve,
    Abi,
    Init,
    Entropy,
    Kat,
    Winsock,
    Dns,
    Tcp,
    Handshake,
    Certificates,
    Get,
    Response,
    Close,
    Free,
}

struct Report {
    file: File,
    done: [bool; STAGES.len()],
}

impl Report {
    fn record(&mut self, line: fmt::Arguments<'_>) -> Result<()> {
        writeln!(self.file, "{line}")?;
        self.file.sync_all()
    }

    fn step<T, E: Debug>(
        &mut self,
        stage: Stage,
        action: impl FnOnce() -> core::result::Result<T, E>,
    ) -> Result<T> {
        let i = stage as usize;
        self.done[i] = true;
        self.record(format_args!("{:02} BEGIN {}", i + 1, STAGES[i]))?;
        match action() {
            Ok(value) => {
                self.record(format_args!("{:02} PASS {}", i + 1, STAGES[i]))?;
                Ok(value)
            }
            Err(error) => {
                self.record(format_args!("{:02} FAIL {} {error:?}", i + 1, STAGES[i]))?;
                Err(ErrorKind::Other.into())
            }
        }
    }

    fn finish(&mut self, passed: bool, offline: bool) -> Result<()> {
        let reason = if passed && offline {
            "offline selection"
        } else {
            "prerequisite failed"
        };
        for (i, label) in STAGES.iter().enumerate() {
            if !self.done[i] {
                self.record(format_args!("{:02} SKIP {label} ({reason})", i + 1))?;
            }
        }
        let status = if passed { "PASS" } else { "FAIL" };
        self.record(format_args!("RESULT {status}"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Offline {
    Load,
    Exports,
    Abi,
    Init,
    Entropy,
    Kat,
    Certificates,
}

struct Network {
    host: String,
    port: u16,
    path: String,
    ca_path: String,
    protocol: Protocol,
    connect_host: Option<String>,
}

enum Plan {
    Offline(Offline),
    Network(Network),
}

impl Plan {
    fn parse() -> Result<Self> {
        let args: Vec<_> = wince::env::args()?.skip(1).collect();
        let invalid = || Error::from(ErrorKind::InvalidInput);
        match args.first().map(String::as_str) {
            None => Ok(Self::Offline(Offline::Certificates)),
            Some("--offline") if args.len() <= 2 => {
                let step = match args.get(1).map(String::as_str).unwrap_or("all") {
                    "load" => Offline::Load,
                    "exports" => Offline::Exports,
                    "abi" => Offline::Abi,
                    "init" => Offline::Init,
                    "entropy" => Offline::Entropy,
                    "kat" => Offline::Kat,
                    "all" | "certificates" => Offline::Certificates,
                    _ => return Err(invalid()),
                };
                Ok(Self::Offline(step))
            }
            Some("--network") if (5..=7).contains(&args.len()) => {
                let host = &args[1];
                let path = &args[3];
                let port = args[2].parse::<u16>().map_err(|_| invalid())?;
                if !valid_host(host)
                    || port == 0
                    || !path.starts_with('/')
                    || path.len() > 2048
                    || !path.bytes().all(|b| (0x21..=0x7e).contains(&b))
                {
                    return Err(invalid());
                }
                let protocol = match args.get(5).map(String::as_str).unwrap_or("both") {
                    "both" => Protocol::Both,
                    "12" => Protocol::Tls12,
                    "13" => Protocol::Tls13,
                    _ => return Err(invalid()),
                };
                Ok(Self::Network(Network {
                    host: host.clone(),
                    port,
                    path: path.clone(),
                    ca_path: args[4].clone(),
                    protocol,
                    connect_host: args.get(6).cloned(),
                }))
            }
            _ => Err(invalid()),
        }
    }
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.bytes().any(|b| b.is_ascii_alphabetic())
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[wince::main]
fn main() {
    let result = run();
    let message = if result.is_ok() {
        "TLS diagnostics passed. See wince-tls-report.txt beside the EXE."
    } else {
        "TLS diagnostics failed. Check wince-tls-report.txt beside the EXE."
    };
    wince::message_box(message);
    if result.is_err() {
        wince::process::exit(1);
    }
}

fn run() -> Result<()> {
    let exe = wince::env::current_exe()?;
    let dir = exe.parent().ok_or(ErrorKind::InvalidInput)?;
    let path = dir.join("wince-tls.dll");
    let mut report = Report {
        file: File::create(dir.join("wince-tls-report.txt"))?,
        done: [false; STAGES.len()],
    };
    report.record(format_args!("EXE {exe}\nDLL {path}"))?;
    network::platform_snapshot(&mut report, "start")?;

    let args: Vec<_> = wince::env::args()?.skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        Some("--installed" | "--hold-installed")
    ) {
        let result = run_installed(&mut report, args[0] == "--hold-installed");
        report.finish(result.is_ok(), true)?;
        return result;
    }

    let plan = match Plan::parse() {
        Ok(plan) => plan,
        Err(error) => {
            report.record(format_args!(
                "FAIL arguments {error}; --offline [load|exports|abi|init|entropy|kat|certificates|all] or --network <host> <port> <path> <CA file> [both|12|13] [connect host]"
            ))?;
            report.finish(false, false)?;
            return Err(error);
        }
    };
    let offline = matches!(plan, Plan::Offline(_));
    let result = run_plan(&path, dir, &plan, &mut report);
    network::platform_snapshot(&mut report, "end")?;
    report.finish(result.is_ok(), offline)?;
    result
}

fn run_installed(report: &mut Report, hold: bool) -> Result<()> {
    let module = report.step(Stage::Load, Module::open_installed)?;
    report.record(format_args!("Loaded DLL {}", module.path()))?;
    let exports = report.step(Stage::Resolve, || module.resolve())?;
    let checked = report.step(Stage::Abi, || exports.check_abi())?;
    let version = module.runtime_version().map_err(|_| ErrorKind::Other)?;
    let version = version.ok_or(ErrorKind::NotFound)?;
    report.record(format_args!(
        "TLS ABI {ABI_VERSION}; WinCE Runtime {version}"
    ))?;
    let runtime = report.step(Stage::Init, || checked.initialize())?;
    report.step(Stage::Kat, || runtime.self_test())?;
    if hold {
        wince::message_box("Shared TLS DLL is loaded. Close this dialog to release it.");
    }
    runtime.shutdown().map_err(|_| ErrorKind::Other)?;
    report.step(Stage::Free, || module.unload())
}

fn run_plan(path: &Path, dir: &Path, plan: &Plan, report: &mut Report) -> Result<()> {
    // SAFETY: the operator deploys the trusted DLL with this EXE in a private
    // app directory. An absolute sibling path selects the versioned ABI.
    let module = report.step(Stage::Load, || unsafe { Module::open(path) })?;
    let result = run_module(&module, dir, plan, report);
    let release = report.step(Stage::Free, || module.unload());
    result.and(release)
}

fn run_module(module: &Module, dir: &Path, plan: &Plan, report: &mut Report) -> Result<()> {
    let limit = match plan {
        Plan::Offline(limit) => *limit,
        Plan::Network(_) => Offline::Certificates,
    };
    if limit == Offline::Load {
        return Ok(());
    }
    let exports = report.step(Stage::Resolve, || module.resolve())?;
    if limit == Offline::Exports {
        return Ok(());
    }
    let checked = report.step(Stage::Abi, || exports.check_abi())?;
    report.record(format_args!("ABI={ABI_VERSION}"))?;
    if limit == Offline::Abi {
        return Ok(());
    }
    let runtime = report.step(Stage::Init, || checked.initialize())?;
    let result = run_runtime(&runtime, dir, plan, limit, report);
    let usage = runtime.memory_usage();
    let shutdown = runtime.shutdown();
    report.record(format_args!("TLS heap before shutdown {usage:?}"))?;
    report.record(format_args!("Library shutdown {shutdown:?}"))?;
    result.and(shutdown.map_err(|_| ErrorKind::Other.into()))
}

fn run_runtime(
    runtime: &Runtime<'_>,
    dir: &Path,
    plan: &Plan,
    limit: Offline,
    report: &mut Report,
) -> Result<()> {
    if limit >= Offline::Entropy {
        report.step(Stage::Entropy, || runtime.entropy_check())?;
    }
    if limit >= Offline::Kat {
        report.step(Stage::Kat, || runtime.self_test())?;
        report.record(format_args!("KAT SHA-256, AES-128-GCM"))?;
    }
    match plan {
        Plan::Offline(Offline::Certificates) => certificates(runtime, report),
        Plan::Offline(_) => Ok(()),
        Plan::Network(config) => network::run(runtime, dir, config, report),
    }
}

fn certificates(runtime: &Runtime<'_>, report: &mut Report) -> Result<()> {
    const CA: &[u8] = include_bytes!("../fixtures/ca.pem");
    const OTHER_CA: &[u8] = include_bytes!("../fixtures/other-ca.pem");
    const LEAF: &[u8] = include_bytes!("../fixtures/server.pem");
    const EXPIRED_LEAF: &[u8] = include_bytes!("../fixtures/expired.pem");
    const HOST: &str = "tls.example.test";

    // Report all four outcomes even if the ROM clock or one verification fails.
    let mut passed = true;
    for (name, ca, leaf, host, flags) in [
        ("valid chain", CA, LEAF, HOST, 0),
        ("untrusted CA", OTHER_CA, LEAF, HOST, UNTRUSTED_CA),
        (
            "wrong hostname",
            CA,
            LEAF,
            "wrong.example.test",
            HOSTNAME_MISMATCH,
        ),
        ("expired certificate", CA, EXPIRED_LEAF, HOST, EXPIRED),
    ] {
        let result = runtime.verify_certificate(ca, leaf, host);
        let ok = match &result {
            Ok(()) => flags == 0,
            Err(error) => {
                flags != 0 && error.status == CERTIFICATE_ERROR && error.verify_flags() == flags
            }
        };
        passed &= ok;
        let status = if ok { "PASS" } else { "FAIL" };
        report.record(format_args!(
            "X.509 {status} {name} expected_verify=0x{flags:08x} {result:?}"
        ))?;
    }
    report.step(Stage::Certificates, || {
        passed.then_some(()).ok_or("certificate matrix failed")
    })
}
