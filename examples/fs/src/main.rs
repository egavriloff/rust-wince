#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use wince::fs::{self, File, OpenOptions};
use wince::io::{ErrorKind, Read, Result, Seek, SeekFrom, Write};

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let path = "\\rust-wince-test.md";

    fs::write(path, "Hello, Windows CE!")?;

    {
        let mut file = OpenOptions::new().append(true).open(path)?;

        file.write_all(b"\r\nWritten from Rust.")?;
        file.sync_all()?;
    }

    {
        let mut file = File::options().read(true).write(true).open(path)?;

        file.seek(SeekFrom::Start(0))?;
        file.write_all(b"Rust!")?;

        file.rewind()?;

        let mut header = [0u8; 5];
        file.read_exact(&mut header)?;

        check(&header == b"Rust!")?;
        check(file.stream_position()? == 5)?;

        let end = file.seek(SeekFrom::End(0))?;
        check(end == 38)?;

        file.sync_all()?;
    }

    let content = fs::read_to_string(path)?;

    check(content == "Rust!, Windows CE!\r\nWritten from Rust.")?;

    wince::message_box(&format!(
        "Filesystem test: OK\n\n\
         OpenOptions: OK\n\
         Append: OK\n\
         Seek: OK\n\
         Read/Write: OK\n\
         Sync: OK\n\n\
         {} bytes\n\n{}",
        content.len(),
        content
    ));

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test() {
        wince::message_box(&format!("Filesystem test failed:\n{}", error));
    }
}
