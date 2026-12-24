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
pub use metadata::{Metadata, metadata};
pub use open_options::OpenOptions;
pub use operations::{
    copy, create_dir, create_dir_all, remove_dir, remove_dir_all, remove_file, rename,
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
