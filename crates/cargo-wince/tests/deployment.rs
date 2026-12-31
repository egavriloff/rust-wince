use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let parent = std::env::temp_dir();
        for index in 0.. {
            let path = parent.join(format!("wince-{name}-{}-{index}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("Create scratch directory: {error}"),
            }
        }
        unreachable!()
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-wince"));
        command
            .current_dir(&self.0)
            .env_remove("WINCE_DEVICE_DEPLOY_DIR");
        command
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(command: &mut Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn read_command(root: &Scratch, path: &str) -> String {
    let shortcut = fs::read_to_string(root.0.join(path)).unwrap();
    let (length, command) = shortcut.split_once('#').unwrap();
    assert_eq!(length.parse::<usize>().unwrap(), command.len());
    command.to_owned()
}

#[test]
fn generates_a_standalone_shortcut() {
    let root = Scratch::new("shortcut");
    run(root.cli().args([
        "wince",
        "shortcut",
        "Test App.lnk",
        r"\Program Files\test.exe",
        "--name",
        "a b",
    ]));
    assert_eq!(
        read_command(&root, "Test App.lnk"),
        r#""\Program Files\test.exe" --name "a b""#
    );
}

#[test]
fn regenerates_all_manager_links_with_config_precedence() {
    let root = Scratch::new("cert-links");
    let args = ["cert-manager-shortcuts", "host output"];
    fs::write(
        root.0.join(".env"),
        "WINCE_DEVICE_DEPLOY_DIR='\\Storage Card\\Wince Trust\\'\n",
    )
    .unwrap();
    run(root.cli().args(args));

    let target = r#""\Storage Card\Wince Trust\cert-manager-signed.exe""#;
    let fixture = r#""\Storage Card\Wince Trust\disposable-test.der""#;
    let ca = r#""\Storage Card\Wince Trust\wince-development-ca.der""#;
    let expected = [
        ("Diagnostics", "diagnostics".into()),
        ("List Stores", "stores".into()),
        ("List Machine ROOT", "list machine ROOT".into()),
        ("List User ROOT", "list user ROOT".into()),
        ("Memory Test", format!("memory {fixture}")),
        ("Import Root CA", format!("import machine ROOT {ca}")),
        (
            "Import Test Certificate",
            format!("import user WinceTest {fixture}"),
        ),
        ("Create Test Store", "create-store user WinceTest".into()),
        ("List Test Store", "list user WinceTest".into()),
        (
            "Remove Test Certificate",
            format!("remove user WinceTest {fixture}"),
        ),
        ("Remove Root CA", format!("remove machine ROOT {ca}")),
    ];
    let bundle = root.0.join("host output");
    assert_eq!(fs::read_dir(&bundle).unwrap().count(), expected.len());
    for (name, arguments) in expected {
        assert_eq!(
            read_command(&root, &format!("host output/{name}.lnk")),
            format!("{target} {arguments}")
        );
    }

    let executable = bundle.join("cert-manager-signed.exe");
    fs::write(&executable, b"existing executable").unwrap();
    run(root
        .cli()
        .env("WINCE_DEVICE_DEPLOY_DIR", r"\FromEnv")
        .args(args));
    assert_eq!(
        read_command(&root, "host output/Diagnostics.lnk"),
        r#""\FromEnv\cert-manager-signed.exe" diagnostics"#
    );
    run(root
        .cli()
        .env("WINCE_DEVICE_DEPLOY_DIR", r"\FromEnv")
        .args(args)
        .args(["--device-dir", "\\"]));
    assert_eq!(
        read_command(&root, "host output/Memory Test.lnk"),
        r#""\cert-manager-signed.exe" memory \disposable-test.der"#
    );
    assert_eq!(fs::read(executable).unwrap(), b"existing executable");
}

#[test]
fn rejects_missing_or_invalid_deployment_directory_before_writing() {
    let root = Scratch::new("invalid-deploy");
    for directory in [None, Some("/tmp/host-directory")] {
        let mut command = root.cli();
        command.args(["cert-manager-shortcuts", "host output"]);
        if let Some(directory) = directory {
            command.args(["--device-dir", directory]);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("WINCE_DEVICE_DEPLOY_DIR"));
        assert!(!root.0.join("host output").exists());
    }
}

#[test]
fn generates_unified_runner_and_manual_cab_links() {
    let root = Scratch::new("execution-trust-links");
    run(root
        .cli()
        .env("WINCE_DEVICE_DEPLOY_DIR", r"\Storage Card\Wince Trust\")
        .args(["execution-trust-shortcuts", "bundle"]));
    let runner = r#""\Storage Card\Wince Trust\ExecutionTrust\trust-runner.exe""#;
    let expected = [
        ("Run All Tests", "run-all"),
        ("Install Unsigned CAB", "cab unsigned"),
        ("Install Signed CAB", "cab signed"),
        ("Record CAB State", "cab-state"),
    ];
    assert_eq!(
        fs::read_dir(root.0.join("bundle")).unwrap().count(),
        expected.len()
    );
    for (name, command) in expected {
        assert_eq!(
            read_command(&root, &format!("bundle/{name}.lnk")),
            format!("{runner} {command}")
        );
    }
}

#[test]
fn generates_exact_privileged_leaf_commands_and_argument_free_wifi_launch() {
    let root = Scratch::new("privileged-trust-links");
    fs::write(
        root.0.join(".env"),
        "WINCE_DEVICE_DEPLOY_DIR='\\Storage Card\\Wince Trust\\'\n",
    )
    .unwrap();
    run(root.cli().args(["privileged-trust-shortcuts", "bundle"]));
    let target = r#""\Storage Card\Wince Trust\cert-manager-signed.exe""#;
    let leaf = r#""\Storage Card\Wince Trust\wince-development.der""#;
    let store = r#""Privileged Execution Trust Authorities""#;
    for (name, action) in [("Import", "import"), ("List", "list"), ("Remove", "remove")] {
        assert_eq!(
            read_command(&root, &format!("bundle/{name} Privileged.lnk")),
            format!("{target} {action} machine {store} {leaf}")
        );
    }
    assert_eq!(
        read_command(
            &root,
            "bundle/WiFiDriverValidation/Record Wi-Fi Device State.lnk"
        ),
        r#""\Storage Card\Wince Trust\WiFiDriverValidation\WiFi-Device-Diagnostic.exe""#
    );
    assert_eq!(fs::read_dir(root.0.join("bundle")).unwrap().count(), 4);
}

#[test]
fn persistence_shortcuts_use_the_configured_path_and_keep_each_write_separate() {
    let root = Scratch::new("persistence-links");
    run(root.cli().args([
        "privileged-persistence-shortcuts",
        "bundle",
        "--device-dir",
        r"\Storage Card\Trust",
    ]));
    let executable = r#""\Storage Card\Trust\cert-manager-signed.exe""#;
    let links = [
        ("01 Baseline", "baseline"),
        ("02 Import and Commit", "commit"),
        ("03 Check After Commit Reset", "after-commit-reset"),
        ("04 CryptoAPI Rollback", "crypto-remove"),
        ("05 CSP Query", "csp-query"),
        ("06 CSP Install", "csp-install"),
        ("07 Check After CSP Reset", "after-csp-reset"),
        ("08 CSP Rollback", "csp-remove"),
    ];
    assert_eq!(
        fs::read_dir(root.0.join("bundle")).unwrap().count(),
        links.len()
    );
    for (name, mode) in links {
        assert_eq!(
            read_command(&root, &format!("bundle/{name}.lnk")),
            format!("{executable} persistence {mode}")
        );
    }
}

#[cfg(unix)]
fn unsigned_pe_fixture() -> Vec<u8> {
    let mut image = vec![0; 0x80 + 24 + 224];
    image[..2].copy_from_slice(b"MZ");
    image[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    image[0x80..0x86].copy_from_slice(b"PE\0\0\xc0\x01");
    image[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    image[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    image[0xf4..0xf8].copy_from_slice(&16u32.to_le_bytes());
    image
}

#[cfg(unix)]
#[test]
fn explicit_unsigned_finalization_bypasses_signing_configuration() {
    let root = Scratch::new("unsigned-build");
    let image = unsigned_pe_fixture();
    fs::write(root.0.join("linked.dll"), &image).unwrap();
    fs::write(root.0.join("product.dll"), b"previous build").unwrap();
    run(root
        .cli()
        .env("WINCE_BUILD_SIGNING", "required")
        .env("WINCE_SIGNING_HOME", "/unavailable")
        .env_remove("WINCE_SIGN_PASSWORD_FILE")
        .args(["finalize", "linked.dll", "product.dll", "--unsigned"]));
    assert_eq!(fs::read(root.0.join("product.dll")).unwrap(), image);
    assert_eq!(fs::read(root.0.join("linked.dll")).unwrap(), image);
}

#[cfg(unix)]
#[test]
fn configured_signing_failure_keeps_previous_build() {
    let root = Scratch::new("required-signing");
    fs::write(root.0.join(".env"), "WINCE_BUILD_SIGNING=required\n").unwrap();
    fs::write(root.0.join("linked.exe"), unsigned_pe_fixture()).unwrap();
    fs::write(root.0.join("product.exe"), b"previous build").unwrap();
    let result = root
        .cli()
        .env_remove("WINCE_BUILD_SIGNING")
        .env("WINCE_SIGNING_HOME", root.0.join("absent"))
        .env("WINCE_SIGNING_IDENTITY", "developer")
        .env("WINCE_SIGNING_PROFILE", "legacy-ce-sha1")
        .args(["finalize", "linked.exe", "product.exe"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("absent"));
    assert_eq!(
        fs::read(root.0.join("product.exe")).unwrap(),
        b"previous build"
    );
}

#[cfg(unix)]
#[test]
fn finalization_rejects_signed_and_in_place_inputs() {
    let root = Scratch::new("finalize-input");
    let mut image = unsigned_pe_fixture();
    image[0x118] = 1; // Nonzero security directory in the PE32 optional header.
    fs::write(root.0.join("signed.dll"), image).unwrap();
    let result = root
        .cli()
        .args(["finalize", "signed.dll", "out.dll", "--unsigned"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unsigned PE input"));
    assert!(!root.0.join("out.dll").exists());

    fs::write(root.0.join("plain.dll"), unsigned_pe_fixture()).unwrap();
    let result = root
        .cli()
        .args(["finalize", "plain.dll", "plain.dll", "--unsigned"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("separate output path"));
}
