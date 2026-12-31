use std::collections::BTreeMap;
use std::ffi::OsString;
#[cfg(unix)]
use std::path::PathBuf;
use std::{env, fs, io};

const HOME: &str = "WINCE_SIGNING_HOME";
const LEGACY_HOME: &str = "WINCE_SIGN_KEYSTORE";
const IDENTITY: &str = "WINCE_SIGNING_IDENTITY";
const PROFILE: &str = "WINCE_SIGNING_PROFILE";
const BUILD_SIGNING: &str = "WINCE_BUILD_SIGNING";

const DEVICE_DEPLOY_DIR: &str = "WINCE_DEVICE_DEPLOY_DIR";

pub(crate) struct Config(BTreeMap<String, String>);

impl Config {
    pub fn load() -> Result<Self, String> {
        let contents = match fs::read_to_string(".env") {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("Read .env: {error}")),
        };
        Ok(Self(parse(&contents)?))
    }

    fn resolve(&self, explicit: Option<&str>, keys: &[&str]) -> Option<OsString> {
        explicit
            .map(OsString::from)
            .or_else(|| keys.iter().find_map(env::var_os))
            .or_else(|| {
                keys.iter()
                    .find_map(|key| self.0.get(*key).map(OsString::from))
            })
    }

    pub fn device_deploy_dir(&self, explicit: Option<&str>) -> Result<String, String> {
        self.resolve(explicit, &[DEVICE_DEPLOY_DIR])
            .ok_or("Set --device-dir or WINCE_DEVICE_DEPLOY_DIR")?
            .into_string()
            .map_err(|_| format!("{DEVICE_DEPLOY_DIR} must be UTF-8"))
    }

    #[cfg(unix)]
    pub fn build_signing(&self) -> Result<bool, String> {
        let value = self.resolve(None, &[BUILD_SIGNING]);
        let Some(value) = value.as_deref() else {
            return Ok(false);
        };
        match value.to_str() {
            Some("required") => Ok(true),
            Some("unsigned") => Ok(false),
            _ => Err(format!("{BUILD_SIGNING} must be required or unsigned")),
        }
    }

    #[cfg(unix)]
    pub fn home(&self, explicit: Option<&str>) -> Result<PathBuf, String> {
        let path = PathBuf::from(
            self.resolve(explicit, &[HOME, LEGACY_HOME])
                .ok_or("Set WINCE_SIGNING_HOME or WINCE_SIGN_KEYSTORE")?,
        );
        if let Ok(rest) = path.strip_prefix("~") {
            let home = env::var_os("HOME").ok_or("HOME is required to expand ~")?;
            Ok(PathBuf::from(home).join(rest))
        } else {
            Ok(path)
        }
    }

    #[cfg(unix)]
    pub fn identity(&self, explicit: Option<&str>) -> Result<String, String> {
        self.resolve(explicit, &[IDENTITY])
            .ok_or("Set --identity/--sign-with or WINCE_SIGNING_IDENTITY")?
            .into_string()
            .map_err(|_| format!("{IDENTITY} must be UTF-8"))
    }

    #[cfg(unix)]
    pub fn profile(&self, explicit: Option<&str>) -> Result<crate::signing::Profile, String> {
        match self.resolve(explicit, &[PROFILE]) {
            Some(value) => value
                .to_str()
                .ok_or_else(|| format!("{PROFILE} must be UTF-8"))?
                .parse(),
            None => Ok(crate::signing::Profile::default()),
        }
    }
}

fn parse(contents: &str) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for (index, line) in contents.lines().enumerate() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        // Keep password file selection process-only. Never source project code
        // or copy values from .env into the process environment.
        if ![
            HOME,
            LEGACY_HOME,
            IDENTITY,
            PROFILE,
            BUILD_SIGNING,
            DEVICE_DEPLOY_DIR,
        ]
        .contains(&key)
        {
            continue;
        }
        let value = value.trim();
        let value = match value.as_bytes().first() {
            Some(b'\'' | b'"') => value
                .get(1..)
                .and_then(|tail| tail.strip_suffix(&value[..1])),
            _ => Some(value),
        };
        let value = value
            .filter(|value| !value.is_empty() && !value.contains('\0'))
            .ok_or_else(|| format!("Invalid {key} value at .env line {}", index + 1))?;
        if values.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(format!("Duplicate {key} at .env line {}", index + 1));
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_only_literal_public_settings() {
        let values = parse("# comment\nWINCE_SIGNING_HOME = '~/Signing Keys'\nWINCE_SIGN_PASSWORD_FILE=/ignored\nUNRELATED=value\n").unwrap();
        assert_eq!(values.len(), 1);
        assert_eq!(values[HOME], "~/Signing Keys");
        assert!(
            parse("WINCE_SIGNING_PROFILE=modern\nWINCE_SIGNING_PROFILE=legacy-ce-sha1").is_err()
        );
        assert!(parse("WINCE_SIGNING_IDENTITY=\"missing quote").is_err());
    }
}
