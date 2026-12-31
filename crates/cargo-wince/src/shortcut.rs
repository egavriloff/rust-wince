use std::fs;
use std::path::Path;

use crate::config::Config;

pub const USAGE: &str = "cargo wince shortcut <output.lnk> <device-exe> [<argument> ...]
cargo wince cert-manager-shortcuts <host-directory> [--device-dir <device-directory>]
cargo wince execution-trust-shortcuts <host-directory> [--device-dir <device-directory>]
cargo wince privileged-trust-shortcuts <host-directory> [--device-dir <device-directory>]
cargo wince privileged-persistence-shortcuts <host-directory> [--device-dir <device-directory>]";

const MAX_COMMAND_LEN: usize = 255; // CE's 256-character target buffer includes its terminator.

fn is_device_path(path: &str) -> bool {
    path.starts_with('\\') && !path.contains(['/', ':', '"', '<', '>', '|', '*', '?'])
}

fn encode(executable: &str, args: &[&str]) -> Result<String, String> {
    if !is_device_path(executable) || executable.ends_with('\\') {
        return Err("Supply an absolute Windows CE executable path with backslashes".into());
    }
    if std::iter::once(executable)
        .chain(args.iter().copied())
        .any(|part| !part.bytes().all(|byte| matches!(byte, b' '..=b'~' | b'\t')))
        || executable.contains('\t')
    {
        return Err("Shortcut paths and arguments must be ASCII single-line text".into());
    }

    let mut command = format!("\"{executable}\"");
    for arg in args {
        command.push(' ');
        quote_argument(arg, &mut command);
    }
    if command.len() > MAX_COMMAND_LEN {
        return Err(format!(
            "Windows CE shortcut commands are limited to {MAX_COMMAND_LEN} characters"
        ));
    }

    // ASCII makes the command's byte and character counts identical.
    Ok(format!("{}#{command}", command.len()))
}

fn quote_argument(arg: &str, command: &mut String) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        command.push_str(arg);
        return;
    }
    command.push('"');
    let mut backslashes = 0;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        // A literal quote needs an escape, and backslashes before it must be doubled.
        let count = if ch == '"' {
            2 * backslashes + 1
        } else {
            backslashes
        };
        command.extend(std::iter::repeat_n('\\', count));
        backslashes = 0;
        command.push(ch);
    }
    command.extend(std::iter::repeat_n('\\', 2 * backslashes));
    command.push('"');
}

fn write_shortcut(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents).map_err(|error| format!("Write {}: {error}", path.display()))
}

pub fn execute(args: impl Iterator<Item = String>) -> Result<(), String> {
    let args: Vec<_> = args.collect();
    let [output, executable, arguments @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let output = Path::new(output);
    if !output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
    {
        return Err("Shortcut output must have a .lnk extension".into());
    }
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    write_shortcut(output, &encode(executable, &arguments)?)
}

pub fn cert_manager(args: impl Iterator<Item = String>) -> Result<(), String> {
    write_batch(args, cert_manager_links)
}

pub fn execution_trust(args: impl Iterator<Item = String>) -> Result<(), String> {
    write_batch(args, execution_trust_links)
}

pub fn privileged_trust(args: impl Iterator<Item = String>) -> Result<(), String> {
    write_batch(args, privileged_trust_links)
}

pub fn privileged_persistence(args: impl Iterator<Item = String>) -> Result<(), String> {
    write_batch(args, persistence_links)
}

type ShortcutBatch = Vec<(&'static str, String)>;

fn write_batch(
    args: impl Iterator<Item = String>,
    links: fn(&str) -> Result<ShortcutBatch, String>,
) -> Result<(), String> {
    let args: Vec<_> = args.collect();
    let (output, explicit) = match args.as_slice() {
        [output] => (output, None),
        [output, option, dir] if option == "--device-dir" => (output, Some(dir.as_str())),
        _ => return Err(USAGE.into()),
    };
    let directory = Config::load()?.device_deploy_dir(explicit)?;
    if !is_device_path(&directory) {
        return Err(
            "WINCE_DEVICE_DEPLOY_DIR must be an absolute Windows CE directory with backslashes"
                .into(),
        );
    }
    let shortcuts = links(directory.trim_end_matches('\\'))?;

    let output = Path::new(output);
    for (name, contents) in shortcuts {
        let path = output.join(name);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Create {}: {error}", parent.display()))?;
        }
        write_shortcut(&path, &contents)?;
        println!("{name}");
    }
    Ok(())
}

fn cert_manager_links(directory: &str) -> Result<ShortcutBatch, String> {
    let executable = format!(r"{directory}\cert-manager-signed.exe");
    let ca = format!(r"{directory}\wince-development-ca.der");
    let fixture = format!(r"{directory}\disposable-test.der");

    let commands: [(&str, &[&str]); 11] = [
        ("Diagnostics.lnk", &["diagnostics"]),
        ("List Stores.lnk", &["stores"]),
        ("List Machine ROOT.lnk", &["list", "machine", "ROOT"]),
        ("List User ROOT.lnk", &["list", "user", "ROOT"]),
        ("Memory Test.lnk", &["memory", &fixture]),
        ("Import Root CA.lnk", &["import", "machine", "ROOT", &ca]),
        (
            "Import Test Certificate.lnk",
            &["import", "user", "WinceTest", &fixture],
        ),
        (
            "Create Test Store.lnk",
            &["create-store", "user", "WinceTest"],
        ),
        ("List Test Store.lnk", &["list", "user", "WinceTest"]),
        (
            "Remove Test Certificate.lnk",
            &["remove", "user", "WinceTest", &fixture],
        ),
        ("Remove Root CA.lnk", &["remove", "machine", "ROOT", &ca]),
    ];

    commands
        .into_iter()
        .map(|(name, args)| Ok((name, encode(&executable, args)?)))
        .collect()
}

fn execution_trust_links(directory: &str) -> Result<ShortcutBatch, String> {
    let directory = format!(r"{directory}\ExecutionTrust");
    let runner = format!(r"{directory}\trust-runner.exe");
    let commands: [(&str, &[&str]); 4] = [
        ("Run All Tests.lnk", &["run-all"]),
        ("Install Unsigned CAB.lnk", &["cab", "unsigned"]),
        ("Install Signed CAB.lnk", &["cab", "signed"]),
        ("Record CAB State.lnk", &["cab-state"]),
    ];
    commands
        .into_iter()
        .map(|(name, args)| Ok((name, encode(&runner, args)?)))
        .collect()
}

fn privileged_trust_links(directory: &str) -> Result<ShortcutBatch, String> {
    let manager = format!(r"{directory}\cert-manager-signed.exe");
    let leaf = format!(r"{directory}\wince-development.der");
    let wifi = format!(r"{directory}\WiFiDriverValidation\WiFi-Device-Diagnostic.exe");
    let store = "Privileged Execution Trust Authorities";
    let commands: [(&str, &str, &[&str]); 4] = [
        (
            "Import Privileged.lnk",
            &manager,
            &["import", "machine", store, &leaf],
        ),
        (
            "List Privileged.lnk",
            &manager,
            &["list", "machine", store, &leaf],
        ),
        (
            "Remove Privileged.lnk",
            &manager,
            &["remove", "machine", store, &leaf],
        ),
        (
            "WiFiDriverValidation/Record Wi-Fi Device State.lnk",
            &wifi,
            &[],
        ),
    ];
    commands
        .into_iter()
        .map(|(name, executable, args)| Ok((name, encode(executable, args)?)))
        .collect()
}

fn persistence_links(directory: &str) -> Result<ShortcutBatch, String> {
    let executable = format!(r"{directory}\cert-manager-signed.exe");
    [
        ("01 Baseline.lnk", "baseline"),
        ("02 Import and Commit.lnk", "commit"),
        ("03 Check After Commit Reset.lnk", "after-commit-reset"),
        ("04 CryptoAPI Rollback.lnk", "crypto-remove"),
        ("05 CSP Query.lnk", "csp-query"),
        ("06 CSP Install.lnk", "csp-install"),
        ("07 Check After CSP Reset.lnk", "after-csp-reset"),
        ("08 CSP Rollback.lnk", "csp-remove"),
    ]
    .into_iter()
    .map(|(name, mode)| Ok((name, encode(&executable, &["persistence", mode])?)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_executable_without_arguments() {
        assert_eq!(
            encode(r"\Windows\clock.exe", &[]).unwrap(),
            r#"20#"\Windows\clock.exe""#
        );
    }

    #[test]
    fn counts_the_full_quoted_command() {
        let shortcut = encode(
            r"\Program Files\demo.exe",
            &[
                "--file",
                r"\My Documents\test.der",
                "",
                r#"a\"b"#,
                r"tail dir\",
                "one\ttwo",
            ],
        )
        .unwrap();
        let (length, command) = shortcut.split_once('#').unwrap();
        assert_eq!(length.parse::<usize>().unwrap(), command.len());
        assert_eq!(
            command,
            concat!(
                r#""\Program Files\demo.exe" --file "\My Documents\test.der" "" "a\\\"b" "tail dir\\" "one"#,
                "\t",
                r#"two""#
            )
        );
    }

    #[test]
    fn rejects_invalid_and_oversize_commands() {
        for executable in ["/tmp/app.exe", r"C:\app.exe", r"app.exe", r"\", "\\x\".exe"] {
            assert!(encode(executable, &[]).is_err(), "{executable:?}");
        }
        for arg in ["bad\0arg", "bad\rarg", "bad\narg", "café"] {
            assert!(encode(r"\a.exe", &[arg]).is_err(), "{arg:?}");
        }
        assert!(
            encode(r"\a.exe", &[&"x".repeat(246)])
                .unwrap()
                .starts_with("255#")
        );
        assert!(encode(r"\a.exe", &[&"x".repeat(247)]).is_err());
    }
}
