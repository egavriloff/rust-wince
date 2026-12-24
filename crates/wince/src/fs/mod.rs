mod file;
mod metadata;
mod open_options;
mod operations;
mod path;
mod read_dir;

use alloc::string::String;
use alloc::vec::Vec;

use crate::io::{Error, ErrorKind, Read, Result, Write};

pub use file::File;
pub use metadata::{Metadata, metadata};
pub use open_options::OpenOptions;
pub use operations::{create_dir, remove_dir, remove_file, rename};
pub use read_dir::{DirEntry, ReadDir, read_dir};

pub fn read(path: &str) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut buf = Vec::new();

    file.read_to_end(&mut buf)?;

    Ok(buf)
}

pub fn read_to_string(path: &str) -> Result<String> {
    let bytes = read(path)?;

    String::from_utf8(bytes).map_err(|_| Error::from(ErrorKind::InvalidData))
}

pub fn write(path: &str, contents: impl AsRef<[u8]>) -> Result<()> {
    let mut file = File::create(path)?;

    file.write_all(contents.as_ref())
}
