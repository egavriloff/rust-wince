//! CE filesystem operations use literal UTF-16 paths, including lone surrogates.
//! Both separators become backslashes. Empty paths (except create_dir_all),
//! NUL, wildcards and paths exceeding 259 UTF-16 units are rejected. Directory
//! searches also need room for the separator and wildcard. Relative paths,
//! roots and trailing separators remain subject to the volume's native rules.
//! Boolean Path queries hide errors. Use try_exists or metadata for diagnostics.
//! Timestamp precision and handle duplication depend on the driver.
mod file;
mod metadata;
mod open_options;
mod operations;
mod path;
mod read_dir;

use alloc::string::String;
use alloc::vec::Vec;

use crate::io::{Error, ErrorKind, Read, Result, Write};
use crate::path::Path;

pub use file::File;
pub use metadata::{
    FileTimes, FileType, Metadata, Permissions, metadata, set_permissions, set_times,
};
pub use open_options::OpenOptions;
pub use operations::{
    DirBuilder, copy, create_dir, create_dir_all, exists, remove_dir, remove_dir_all, remove_file,
    rename,
};
pub use read_dir::{DirEntry, ReadDir, read_dir};

pub fn read<P: AsRef<Path>>(path: P) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut buf = Vec::new();

    file.read_to_end(&mut buf)?;

    Ok(buf)
}

pub fn read_to_string<P: AsRef<Path>>(path: P) -> Result<String> {
    let bytes = read(path)?;

    String::from_utf8(bytes).map_err(|_| Error::from(ErrorKind::InvalidData))
}

pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C) -> Result<()> {
    let mut file = File::create(path)?;

    file.write_all(contents.as_ref())
}
