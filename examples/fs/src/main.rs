#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use wince::fs;
use wince::io::{ErrorKind, Result};

fn test() -> Result<()> {
    let path = "\\rust-wince-test.md";
    let expected = "# Hello, Windows CE!\r\n\r\nWritten from Rust.";

    fs::write(path, expected)?;

    let content = fs::read_to_string(path)?;

    if content != expected {
        return Err(ErrorKind::InvalidData.into());
    }

    wince::message_box(&format!(
        "Filesystem test: OK\n\n{} bytes\n\n{}",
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
