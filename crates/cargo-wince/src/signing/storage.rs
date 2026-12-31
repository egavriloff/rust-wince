use std::fs::{self, DirBuilder};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, process};

pub struct KeyStore(PathBuf);

pub struct Identity {
    pub cert: PathBuf,
    pub key: PathBuf,
    pub ca: bool,
}

impl KeyStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = private_path(path, true)?;
        Ok(Self(path))
    }

    fn entry(&self, id: &str) -> Result<PathBuf, String> {
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(
                "Identity must contain 1–64 ASCII letters, digits, hyphens or underscores"
                    .to_owned(),
            );
        }
        Ok(self.0.join(id))
    }

    pub fn create(
        &self,
        id: &str,
        populate: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let entry = self.entry(id)?;
        private_dir(&entry).map_err(|error| format!("{}: {error}", entry.display()))?;
        let mut unfinished = Scratch(entry);
        let stage = Scratch::new(&self.0)?;
        populate(&stage.0)?;
        // cert.pem is the readiness marker, published after the key and metadata.
        for name in ["key.pem", "role", "cert.pem"] {
            let source = stage.0.join(name);
            if name == "cert.pem" || source.exists() {
                fs::rename(source, unfinished.0.join(name)).map_err(|e| e.to_string())?;
            }
        }
        unfinished.0.clear();
        Ok(())
    }

    pub fn certificate(&self, id: &str) -> Result<PathBuf, String> {
        let dir = private_path(&self.entry(id)?, true)?;
        let cert = dir.join("cert.pem");
        if !cert.is_file() {
            return Err(format!("No certificate for identity {id:?}"));
        }
        Ok(cert)
    }

    pub fn identity(&self, id: &str) -> Result<Identity, String> {
        let cert = self.certificate(id)?;
        let dir = cert.parent().unwrap();
        let key_path = dir.join("key.pem");
        if !key_path.exists() {
            return Err(format!("No signing key for identity {id:?}"));
        }
        let key = private_path(&key_path, false)?;
        let role = fs::read_to_string(dir.join("role")).map_err(|e| e.to_string())?;
        let ca = match role.as_str() {
            "ca" => true,
            "signer" => false,
            _ => return Err(format!("Invalid identity role for {id:?}")),
        };
        Ok(Identity { cert, key, ca })
    }

    pub fn password(&self, name: &str) -> Result<PathBuf, String> {
        let path = env::var_os(name).ok_or_else(|| format!("Set {name}"))?;
        let path = private_path(Path::new(&path), false)?;
        let mut bytes = Vec::new();
        fs::File::open(&path)
            .and_then(|file| file.take(130).read_to_end(&mut bytes))
            .map_err(|error| format!("{name}: {error}"))?;
        let line = bytes.split(|&byte| byte == b'\n').next().unwrap();
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if !(16..=128).contains(&line.len()) || !line.iter().all(u8::is_ascii_graphic) {
            return Err(format!(
                "{name} must start with 16–128 printable ASCII characters without spaces"
            ));
        }
        Ok(path)
    }
}

fn private_path(path: &Path, directory: bool) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!(
            "An absolute private path is required: {}",
            path.display()
        ));
    }
    let check = |error| format!("{}: {error}", path.display());
    let metadata = fs::symlink_metadata(path).map_err(check)?;
    let valid_type = if directory {
        metadata.is_dir()
    } else {
        metadata.is_file()
    };
    if !valid_type || metadata.mode() & 0o077 != 0 || (!directory && metadata.nlink() != 1) {
        return Err(format!(
            "Expected a private non-symlink path with no group or other access: {}",
            path.display()
        ));
    }
    let resolved = path.canonicalize().map_err(check)?;
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    if resolved.ancestors().any(|dir| dir.join(".git").exists())
        || cwd
            .ancestors()
            .any(|dir| dir.join("Cargo.toml").is_file() && resolved.starts_with(dir))
    {
        return Err(format!(
            "Private material must be outside the repository: {}",
            resolved.display()
        ));
    }
    Ok(resolved)
}

fn private_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(parent: &Path) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = parent.join(format!(".wince-sign-{}-{index}", process::id()));
            match private_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(format!("{}: {error}", parent.display())),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Stage beside the output and publish a complete file without following or
/// replacing an existing destination, including in-place signing requests.
pub fn publish(
    output: &Path,
    operation: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    stage_output(output, operation, |staged, output| {
        fs::hard_link(staged, output)
    })
}

/// Replace a build product only after its complete replacement is ready.
pub fn replace(
    output: &Path,
    operation: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    stage_output(output, operation, |staged, output| {
        fs::rename(staged, output)
    })
}

fn stage_output(
    output: &Path,
    operation: impl FnOnce(&Path) -> Result<(), String>,
    publish: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let output = cwd.join(output);
    let parent = output.parent().ok_or("Output must name a file")?;
    let stage = Scratch::new(parent)?;
    let staged = stage.0.join("output");
    operation(&staged)?;
    publish(&staged, &output).map_err(|e| format!("{}: {e}", output.display()))
}
