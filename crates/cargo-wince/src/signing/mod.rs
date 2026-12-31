//! Host-only signing commands. The backend owns all cryptographic operations.
mod authenticode;
mod backend;
mod storage;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use crate::config::Config;
use backend::{Authenticode, OpenSsl, SigningTools};
use storage::KeyStore;

pub const USAGE: &str = "\
cargo wince cert generate <id> [--ca | --issuer <id>] [--profile <profile>]
cargo wince cert inspect <certificate> [--format <pem|der>]
cargo wince cert import <id> <certificate> [--format <pem|der>]
cargo wince cert export <id> <output> [--format <pem|der>]
cargo wince sign <input> <output> [--identity <id>] [--profile <profile>]
cargo wince verify <input> [--trust <anchors.pem>] [--identity <id>] [--profile <profile>]
Keystore commands accept --signing-home <directory>.
Profiles: modern (default), legacy-ce-sha1";

#[derive(Clone, Copy, Default)]
pub enum Profile {
    #[default]
    Modern,
    LegacyCeSha1,
}

impl Profile {
    fn digest(self) -> &'static str {
        match self {
            Self::Modern => "sha256",
            Self::LegacyCeSha1 => "sha1",
        }
    }

    fn auth_level(self) -> &'static str {
        match self {
            Self::Modern => "2",
            Self::LegacyCeSha1 => "0",
        }
    }

    fn digest_oid(self) -> &'static [u8] {
        match self {
            Self::Modern => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01],
            Self::LegacyCeSha1 => &[0x2b, 0x0e, 0x03, 0x02, 0x1a],
        }
    }
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "modern" => Ok(Self::Modern),
            "legacy-ce-sha1" => Ok(Self::LegacyCeSha1),
            _ => Err(format!("Unknown signing profile {name:?}")),
        }
    }
}

pub fn sign(
    input: &Path,
    output: &Path,
    id: Option<&str>,
    profile: Option<&str>,
    home: Option<&str>,
) -> Result<(), String> {
    sign_output(input, output, id, profile, home, false)
}

fn sign_output(
    input: &Path,
    output: &Path,
    id: Option<&str>,
    profile: Option<&str>,
    home: Option<&str>,
    replace: bool,
) -> Result<(), String> {
    let config = Config::load()?;
    let profile = config.profile(profile)?;
    let id = config.identity(id)?;
    let store = KeyStore::open(&config.home(home)?)?;
    let identity = store.identity(&id)?;
    let password = store.password("WINCE_SIGN_PASSWORD_FILE")?;
    let tools = SigningTools;
    let sign = |staged: &Path| tools.sign(input, staged, &identity, &password, profile);
    if replace {
        storage::replace(output, sign)?;
    } else {
        storage::publish(output, sign)?;
    }
    println!("Signed {}", output.display());
    Ok(())
}

/// Options shared by the Rust EXE build and post-link finalization.
#[derive(Default)]
pub struct BuildOptions {
    pub signed: Option<bool>,
    pub identity: Option<String>,
    pub profile: Option<String>,
    pub home: Option<String>,
}

impl BuildOptions {
    pub fn has_identity_options(&self) -> bool {
        self.identity.is_some() || self.profile.is_some() || self.home.is_some()
    }

    pub fn enabled(&self) -> Result<bool, String> {
        let enabled = match self.signed {
            Some(explicit) => explicit,
            None => Config::load()?.build_signing()?,
        };
        if !enabled && self.has_identity_options() {
            return Err(
                "Signing options require --signed, --signed-out or WINCE_BUILD_SIGNING=required"
                    .to_owned(),
            );
        }
        Ok(enabled)
    }

    pub fn finalize(&self, input: &Path, output: &Path, signed: bool) -> Result<(), String> {
        let input_path = input.canonicalize().map_err(|error| error.to_string())?;
        if output.canonicalize().is_ok_and(|path| path == input_path) {
            return Err("Build finalization requires a separate output path".to_owned());
        }
        authenticode::require_unsigned_pe(&input_path)?;
        if signed {
            sign_output(
                &input_path,
                output,
                self.identity.as_deref(),
                self.profile.as_deref(),
                self.home.as_deref(),
                true,
            )?;
            println!("signer_identity=matched");
        } else {
            storage::replace(output, |staged| {
                fs::copy(&input_path, staged).map_err(|error| error.to_string())?;
                Ok(())
            })?;
            println!("Unsigned {}", output.display());
        }
        Ok(())
    }
}

pub fn execute(command: &str, mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let operation = if command == "cert" {
        args.next().ok_or(USAGE)?
    } else {
        command.to_owned()
    };
    let (arity, valued, allow_ca): (usize, &[&str], bool) = match (command, operation.as_str()) {
        ("cert", "generate") => (1, &["--issuer", "--profile", "--signing-home"], true),
        ("cert", "inspect") => (1, &["--format"], false),
        ("cert", "import" | "export") => (2, &["--format", "--signing-home"], false),
        ("sign", "sign") => (2, &["--identity", "--profile", "--signing-home"], false),
        ("verify", "verify") => (
            1,
            &["--trust", "--profile", "--identity", "--signing-home"],
            false,
        ),
        _ => return Err(USAGE.to_owned()),
    };
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    let mut ca = false;
    while let Some(arg) = args.next() {
        if valued.contains(&arg.as_str()) {
            let value = args
                .next()
                .filter(|value| !value.starts_with("--") && !value.is_empty())
                .ok_or_else(|| format!("{arg} requires a value"))?;
            if options.insert(arg.clone(), value).is_some() {
                return Err(format!("Duplicate option {arg}"));
            }
        } else if arg == "--ca" && allow_ca && !ca {
            ca = true;
        } else if arg.starts_with('-') {
            return Err(format!("Unexpected argument {arg:?}"));
        } else {
            positional.push(arg);
        }
    }
    if positional.len() != arity {
        return Err(USAGE.to_owned());
    }
    let option = |key| options.get(key).map(String::as_str);
    let open_store = || KeyStore::open(&Config::load()?.home(option("--signing-home"))?);
    let format = match option("--format").unwrap_or("pem") {
        "pem" => "PEM",
        "der" => "DER",
        _ => return Err("Certificate format must be pem or der".to_owned()),
    };
    let first = &positional[0];
    let tools = SigningTools;
    match operation.as_str() {
        "generate" => {
            if ca && option("--issuer").is_some() {
                return Err("--ca and --issuer are mutually exclusive".to_owned());
            }
            let config = Config::load()?;
            let profile = config.profile(option("--profile"))?;
            let store = KeyStore::open(&config.home(option("--signing-home"))?)?;
            let issuer = option("--issuer")
                .map(|id| store.identity(id))
                .transpose()?;
            if issuer.as_ref().is_some_and(|identity| !identity.ca) {
                return Err("Issuer must be a generated CA identity".to_owned());
            }
            let password = store.password("WINCE_SIGN_PASSWORD_FILE")?;
            let issuer_password = issuer
                .as_ref()
                .map(|_| store.password("WINCE_SIGN_ISSUER_PASSWORD_FILE"))
                .transpose()?;
            store.create(first, |dir| {
                tools.generate(
                    dir,
                    first,
                    ca,
                    profile,
                    &password,
                    issuer.as_ref().zip(issuer_password.as_deref()),
                )
            })
        }
        "inspect" => tools.inspect(Path::new(first), format),
        "import" => open_store()?.create(first, |dir| {
            tools.convert(
                Path::new(&positional[1]),
                format,
                &dir.join("cert.pem"),
                "PEM",
            )
        }),
        "export" => {
            let cert = open_store()?.certificate(first)?;
            storage::publish(Path::new(&positional[1]), |output| {
                tools.convert(&cert, "PEM", output, format)
            })
        }
        "sign" => sign(
            Path::new(first),
            Path::new(&positional[1]),
            option("--identity"),
            option("--profile"),
            option("--signing-home"),
        ),
        "verify" => {
            let config = Config::load()?;
            let profile = config.profile(option("--profile"))?;
            // Keep legacy integrity-only verification unless explicitly requested.
            let expected = option("--identity")
                .map(|id| open_store()?.certificate(id))
                .transpose()?;
            if expected.is_none() && option("--signing-home").is_some() {
                return Err("verify --signing-home requires --identity".to_owned());
            }
            println!("device_authorization=not_evaluated");
            tools.verify(
                Path::new(first),
                option("--trust").map(Path::new),
                expected.as_deref(),
                profile,
            )
        }
        _ => unreachable!(),
    }
}
