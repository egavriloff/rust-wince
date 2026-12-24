#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use wince::fs::{self, File};
use wince::io::{BufRead, BufReader, ErrorKind, Read, Result};

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let path = "\\rust-wince-io-test.txt";
    let content = "First line\nВторая строка\nLast line";

    fs::write(path, content)?;

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8, file);

    check(reader.capacity() == 8)?;

    let mut line = String::new();

    let count = reader.read_line(&mut line)?;
    check(count == "First line\n".len())?;
    check(line == "First line\n")?;

    line.clear();

    let count = reader.read_line(&mut line)?;
    check(count == "Вторая строка\n".len())?;
    check(line == "Вторая строка\n")?;

    line.clear();

    let count = reader.read_line(&mut line)?;
    check(count == "Last line".len())?;
    check(line == "Last line")?;

    line.clear();

    check(reader.read_line(&mut line)? == 0)?;
    check(line.is_empty())?;

    drop(reader);

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8, file);

    let mut bytes = Vec::new();

    let count = reader.read_until(b'\n', &mut bytes)?;
    check(count == "First line\n".len())?;
    check(bytes == b"First line\n")?;

    bytes.clear();

    reader.read_to_end(&mut bytes)?;
    check(bytes == "Вторая строка\nLast line".as_bytes())?;

    drop(reader);

    fs::remove_file(path)?;

    wince::message_box(
        "Buffered I/O test: OK\n\n\
         BufReader: OK\n\
         Custom capacity: OK\n\
         ReadLine: OK\n\
         UTF-8: OK\n\
         ReadUntil: OK\n\
         ReadToEnd: OK\n\
         EOF: OK\n\
         Cleanup: OK",
    );

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test() {
        wince::message_box(&format!("Buffered I/O test failed:\n{}", error));
    }
}
