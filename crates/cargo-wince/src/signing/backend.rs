use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use super::Profile;
use super::authenticode::{self, Format};
use super::storage::{Identity, Scratch};

pub trait OpenSsl {
    fn generate(
        &self,
        dir: &Path,
        name: &str,
        ca: bool,
        profile: Profile,
        password: &Path,
        issuer: Option<(&Identity, &Path)>,
    ) -> Result<(), String>;
    fn inspect(&self, input: &Path, format: &str) -> Result<(), String>;
    fn convert(&self, input: &Path, from: &str, output: &Path, to: &str) -> Result<(), String>;
}

pub trait Authenticode {
    fn sign(
        &self,
        input: &Path,
        output: &Path,
        identity: &Identity,
        password: &Path,
        profile: Profile,
    ) -> Result<(), String>;
    fn verify(
        &self,
        input: &Path,
        anchors: Option<&Path>,
        expected_signer: Option<&Path>,
        profile: Profile,
    ) -> Result<(), String>;
}

pub struct SigningTools;

fn execute(command: &mut Command) -> Result<Output, String> {
    command
        .env("LC_ALL", "C")
        .env_remove("WINCE_SIGN_PASSWORD_FILE")
        .env_remove("WINCE_SIGN_ISSUER_PASSWORD_FILE")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not run {:?}: {error}", command.get_program()))
}

fn checked(command: &mut Command) -> Result<Output, String> {
    let output = execute(command)?;
    if output.status.success() {
        return Ok(output);
    }
    Err(format!(
        "{:?} failed ({}): {}{}",
        command.get_program(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn password_arg(path: &Path) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from("file:");
    argument.push(path);
    argument
}

impl OpenSsl for SigningTools {
    fn generate(
        &self,
        dir: &Path,
        name: &str,
        ca: bool,
        profile: Profile,
        password: &Path,
        issuer: Option<(&Identity, &Path)>,
    ) -> Result<(), String> {
        let key = dir.join("key.pem");
        let cert = dir.join("cert.pem");
        let config = dir.join("extensions.cnf");
        let csr = dir.join("request.pem");
        let hash = format!("-{}", profile.digest());
        let subject = format!("/CN={name}");
        let (role, extensions, days) = if ca {
            (
                "ca",
                "basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign",
                "3650",
            )
        } else {
            (
                "signer",
                "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=codeSigning",
                "365",
            )
        };
        fs::write(&config, format!("[req]\ndistinguished_name=dn\n[dn]\n[extensions]\nsubjectKeyIdentifier=hash\n{extensions}\n"))
            .map_err(|e| e.to_string())?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&key)
            .map_err(|e| e.to_string())?;
        checked(
            Command::new("openssl")
                .args([
                    "genpkey",
                    "-algorithm",
                    "RSA",
                    "-pkeyopt",
                    "rsa_keygen_bits:2048",
                    "-aes-256-cbc",
                    "-pass",
                ])
                .arg(password_arg(password))
                .arg("-out")
                .arg(&key),
        )?;
        let mut req = Command::new("openssl");
        req.args(["req", "-new", &hash, "-subj", &subject, "-config"])
            .arg(&config)
            .arg("-key")
            .arg(&key)
            .arg("-passin")
            .arg(password_arg(password));
        if let Some((issuer, issuer_password)) = issuer {
            checked(req.arg("-out").arg(&csr))?;
            // With no serial file OpenSSL generates a random serial, so
            // concurrent issuances need no shared mutable CA counter.
            checked(
                Command::new("openssl")
                    .args(["x509", "-req", &hash, "-days", days, "-in"])
                    .arg(&csr)
                    .arg("-CA")
                    .arg(&issuer.cert)
                    .arg("-CAkey")
                    .arg(&issuer.key)
                    .arg("-passin")
                    .arg(password_arg(issuer_password))
                    .arg("-extfile")
                    .arg(&config)
                    .args(["-extensions", "extensions", "-out"])
                    .arg(&cert),
            )?;
        } else {
            checked(
                req.args(["-x509", "-days", days, "-extensions", "extensions", "-out"])
                    .arg(&cert),
            )?;
        }
        fs::write(dir.join("role"), role).map_err(|e| e.to_string())
    }

    fn inspect(&self, input: &Path, format: &str) -> Result<(), String> {
        let details = checked(
            Command::new("openssl")
                .args(["x509", "-inform", format, "-in"])
                .arg(input)
                .args(["-noout", "-text", "-sha256", "-fingerprint"]),
        )?;
        print!("{}", String::from_utf8_lossy(&details.stdout));
        Ok(())
    }

    fn convert(&self, input: &Path, from: &str, output: &Path, to: &str) -> Result<(), String> {
        checked(
            Command::new("openssl")
                .args(["x509", "-inform", from, "-in"])
                .arg(input)
                .args(["-outform", to, "-out"])
                .arg(output),
        )?;
        Ok(())
    }
}

impl Authenticode for SigningTools {
    fn sign(
        &self,
        input: &Path,
        output: &Path,
        identity: &Identity,
        password: &Path,
        profile: Profile,
    ) -> Result<(), String> {
        if identity.ca {
            return Err("A CA identity cannot sign artifacts".to_owned());
        }
        let stage = Scratch::new(output.parent().unwrap())?;
        let snapshot = stage.0.join("input");
        fs::copy(input, &snapshot).map_err(|e| e.to_string())?;
        let format = Format::read(&snapshot)?;
        if extract(&snapshot, &stage.0.join("previous.der"))? {
            return Err("Input already has an embedded signature".to_owned());
        }
        let result = execute(
            Command::new("osslsigncode")
                .args(["sign", "-h", profile.digest(), "-certs"])
                .arg(&identity.cert)
                .arg("-key")
                .arg(&identity.key)
                .arg("-readpass")
                .arg(password)
                .arg("-in")
                .arg(&snapshot)
                .arg("-out")
                .arg(output),
        )?;
        if !result.status.success() {
            return Err(format!("osslsigncode signing failed ({})", result.status));
        }
        let signer = verify_integrity(output, &stage.0, format, profile)?
            .ok_or("Signing backend did not embed a signature")?;
        check_signer(&signer, &identity.cert)
    }

    fn verify(
        &self,
        input: &Path,
        anchors: Option<&Path>,
        expected_signer: Option<&Path>,
        profile: Profile,
    ) -> Result<(), String> {
        let stage = Scratch::new(&std::env::temp_dir())?;
        let snapshot = stage.0.join("input");
        fs::copy(input, &snapshot).map_err(|e| e.to_string())?;
        let result = Format::read(&snapshot)
            .and_then(|format| verify_integrity(&snapshot, &stage.0, format, profile));
        let signer = match result {
            Ok(Some(signer)) => signer,
            Ok(None) => {
                println!("signature=unsigned\nhost_trust=not_evaluated");
                return Err("Artifact is unsigned".to_owned());
            }
            Err(error) => {
                println!("signature=not_verified\nhost_trust=not_evaluated");
                return Err(error);
            }
        };
        println!("signature=valid");
        if let Some(expected) = expected_signer {
            if let Err(error) = check_signer(&signer, expected) {
                println!("signer_identity=not_matched\nhost_trust=not_evaluated");
                return Err(error);
            }
            println!("signer_identity=matched");
        }
        let Some(anchors) = anchors else {
            println!("host_trust=not_requested");
            return Ok(());
        };
        let result = check_eku(&signer).and_then(|()| {
            checked(
                Command::new("openssl")
                    .args(["smime", "-verify", "-inform", "DER", "-in"])
                    .arg(stage.0.join("signature.der"))
                    .args([
                        "-purpose",
                        "any",
                        "-auth_level",
                        profile.auth_level(),
                        "-no-CApath",
                        "-no-CAstore",
                        "-CAfile",
                    ])
                    .arg(anchors)
                    .args(["-out", "/dev/null"]),
            )?;
            Ok(())
        });
        if let Err(error) = result {
            println!("host_trust=not_established");
            return Err(error);
        }
        println!("host_trust=trusted");
        Ok(())
    }
}

fn check_signer(signer: &Path, expected: &Path) -> Result<(), String> {
    let der = |path: &Path| {
        checked(
            Command::new("openssl")
                .args(["x509", "-in"])
                .arg(path)
                .args(["-outform", "DER"]),
        )
        .map(|output| output.stdout)
    };
    if der(signer)? != der(expected)? {
        return Err("Embedded signer does not match the selected certificate".to_owned());
    }
    check_eku(signer)
}

fn extract(input: &Path, signature: &Path) -> Result<bool, String> {
    let result = execute(
        Command::new("osslsigncode")
            .args(["extract-signature", "-in"])
            .arg(input)
            .arg("-out")
            .arg(signature),
    )?;
    if result.status.success() {
        return Ok(true);
    }
    if [&result.stdout, &result.stderr].iter().any(|stream| {
        String::from_utf8_lossy(stream)
            .lines()
            .any(|line| line.trim() == "No signature found")
    }) {
        return Ok(false);
    }
    Err(format!(
        "Could not extract signature: {}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    ))
}

fn verify_integrity(
    input: &Path,
    dir: &Path,
    format: Format,
    profile: Profile,
) -> Result<Option<std::path::PathBuf>, String> {
    let signature = dir.join("signature.der");
    if !extract(input, &signature)? {
        return Ok(None);
    }
    let content = dir.join("verified.content");
    let signer = dir.join("signer.pem");
    checked(
        Command::new("openssl")
            .args(["smime", "-verify", "-noverify", "-inform", "DER", "-in"])
            .arg(&signature)
            .arg("-out")
            .arg(&content)
            .arg("-signer")
            .arg(&signer),
    )?;
    let read = |file| fs::read(file).map_err(|e| e.to_string());
    let signers = fs::read_to_string(&signer).map_err(|e| e.to_string())?;
    if signers.matches("-----BEGIN CERTIFICATE-----").count() != 1 {
        return Err("Expected exactly one primary signer".to_owned());
    }
    let expected = dir.join("expected.der");
    checked(
        Command::new("osslsigncode")
            .args(["extract-data", "-h", profile.digest(), "-in"])
            .arg(input)
            .arg("-out")
            .arg(&expected),
    )?;
    authenticode::compare(
        &read(signature)?,
        &read(content)?,
        &read(expected)?,
        format,
        profile,
    )?;
    Ok(Some(signer))
}

fn check_eku(signer: &Path) -> Result<(), String> {
    let output = checked(
        Command::new("openssl")
            .args(["x509", "-in"])
            .arg(signer)
            .args([
                "-noout",
                "-ext",
                "basicConstraints,keyUsage,extendedKeyUsage",
            ]),
    )?;
    let extensions = String::from_utf8_lossy(&output.stdout);
    let mut lines = extensions.lines();
    let mut code_signing = false;
    while let Some(header) = lines.next() {
        let header = header.trim();
        if header.starts_with("X509v3 Basic Constraints:") {
            if lines.next().is_some_and(|value| value.contains("CA:TRUE")) {
                return Err("Signer is a CA certificate".to_owned());
            }
        } else if header.starts_with("X509v3 Key Usage:") {
            if !lines.next().is_some_and(|value| {
                value
                    .split(',')
                    .any(|usage| usage.trim() == "Digital Signature")
            }) {
                return Err("Signer Key Usage does not include Digital Signature".to_owned());
            }
        } else if header.starts_with("X509v3 Extended Key Usage:") {
            code_signing = lines.next().is_some_and(|value| {
                value
                    .split(',')
                    .any(|usage| matches!(usage.trim(), "Code Signing" | "1.3.6.1.5.5.7.3.3"))
            });
        }
    }
    if !code_signing {
        return Err("Signer certificate lacks the Code Signing EKU".to_owned());
    }
    Ok(())
}
