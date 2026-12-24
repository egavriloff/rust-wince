#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use wince::fs;
use wince::io::{ErrorKind, Result};

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let dir = "\\rust-wince-test";
    let original = "\\rust-wince-test\\original.md";
    let renamed = "\\rust-wince-test\\renamed.md";
    let content = "# Hello from Rust!";

    match fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }

    fs::write(original, content)?;

    let metadata = fs::metadata(original)?;

    check(metadata.is_file())?;
    check(metadata.len() == content.len() as u64)?;
    check(fs::metadata(dir)?.is_dir())?;

    fs::rename(original, renamed)?;

    check(fs::read_to_string(renamed)? == content)?;

    let mut found = false;
    let mut count = 0;

    for entry in fs::read_dir(dir)? {
        let entry = entry?;

        count += 1;

        if entry.file_name() == "renamed.md" {
            check(entry.metadata()?.is_file())?;
            check(entry.path() == renamed)?;
            found = true;
        }
    }

    check(found)?;

    fs::remove_file(renamed)?;
    fs::remove_dir(dir)?;

    wince::message_box(&format!(
        "Filesystem test: OK\n\n\
         Create directory: OK\n\
         Metadata: OK\n\
         Rename: OK\n\
         ReadDir: OK\n\
         Remove file: OK\n\
         Remove directory: OK\n\n\
         Entries: {}\n\
         File size: {} bytes",
        count,
        metadata.len(),
    ));

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test() {
        wince::message_box(&format!("Filesystem test failed:\n{}", error));
    }
}
