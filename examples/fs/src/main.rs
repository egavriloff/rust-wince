#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use wince::fs;
use wince::io::{ErrorKind, Result};
use wince::path::PathBuf;

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let dir = PathBuf::from("\\rust-wince-test");
    let original = dir.join("original.md");
    let renamed = dir.join("заметки.md");
    let copied = dir.join("copy.md");
    let content = "# Hello from Rust!";

    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }

    check(dir.exists())?;
    check(dir.try_exists()?)?;
    check(dir.is_dir())?;
    check(!dir.is_file())?;

    check(!original.exists())?;
    check(!original.try_exists()?)?;

    fs::write(&original, content)?;

    check(original.exists())?;
    check(original.try_exists()?)?;
    check(original.is_file())?;
    check(!original.is_dir())?;
    check(original.metadata()?.len() == content.len() as u64)?;

    let metadata = fs::metadata(&original)?;

    check(metadata.is_file())?;
    check(metadata.len() == content.len() as u64)?;
    check(fs::metadata(&dir)?.is_dir())?;

    fs::rename(&original, &renamed)?;

    check(fs::read_to_string(&renamed)? == content)?;

    let copied_bytes = fs::copy(&renamed, &copied)?;

    check(copied_bytes == content.len() as u64)?;
    check(fs::read_to_string(&copied)? == content)?;

    fs::write(&copied, "Old content")?;

    let copied_bytes = fs::copy(&renamed, &copied)?;

    check(copied_bytes == content.len() as u64)?;
    check(fs::read_to_string(&copied)? == content)?;

    fs::remove_file(&copied)?;

    let mut found = false;
    let mut count = 0;

    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        count += 1;

        if entry.file_name() == "заметки.md" {
            check(entry.metadata()?.is_file())?;
            check(entry.path() == renamed)?;
            check(entry.path().extension() == Some("md"))?;
            found = true;
        }
    }

    check(found)?;

    let nested = dir.join("nested");
    let deep = nested.join("level2").join("level3");

    fs::create_dir_all(&deep)?;
    check(fs::metadata(&deep)?.is_dir())?;

    fs::create_dir_all(&deep)?;

    let nested_file = nested.join("first.md");
    let deep_file = deep.join("second.md");

    fs::write(&nested_file, "First file")?;
    fs::write(&deep_file, "Second file")?;

    check(fs::read_to_string(&deep_file)? == "Second file")?;

    fs::remove_dir_all(&nested)?;

    match fs::metadata(&nested) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
        Ok(_) => return Err(ErrorKind::InvalidData.into()),
    }

    fs::remove_file(&renamed)?;
    fs::remove_dir(&dir)?;

    wince::message_box(&format!(
        "Filesystem test: OK\n\n\
         Path integration: OK\n\
         Path methods: OK\n\
         Unicode filename: OK\n\
         Metadata: OK\n\
         Rename: OK\n\
         Copy: OK\n\
         Copy overwrite: OK\n\
         ReadDir: OK\n\
         CreateDirAll: OK\n\
         RemoveDirAll: OK\n\
         Cleanup: OK\n\n\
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
