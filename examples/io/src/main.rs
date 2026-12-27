#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;
use alloc::format;

mod edge_cases;

mod checks;
use wince::{
    fs,
    io::{ErrorKind, Result},
};
fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let dir = r"\rust-wince-io";
    fs::create_dir(dir)?;
    let path = r"\rust-wince-io\test.txt";
    let copy_path = r"\rust-wince-io\copy.txt";

    checks::read_line(path)?;
    checks::until(path)?;
    checks::write(path)?;
    checks::lines(path)?;
    checks::text(path)?;
    checks::seek_read(path)?;
    checks::seek_write(path)?;
    checks::copy(path, copy_path)?;
    fs::remove_file(copy_path)?;
    edge_cases::test_read()?;
    edge_cases::test_write()?;
    edge_cases::test_zero_capacity()?;
    fs::remove_file(path)?;
    fs::remove_dir(dir)?;

    wince::text_dialog(
        "Buffered I/O tests",
        "Buffered I/O test: OK\n\n\
         BufReader: OK\n\
         Custom capacity: OK\n\
         ReadLine: OK\n\
         UTF-8: OK\n\
         ReadUntil: OK\n\
         ReadToEnd: OK\n\
         EOF: OK\n\
         BufWriter: OK\n\
         Auto flush: OK\n\
         Explicit flush: OK\n\
         Direct write: OK\n\
         Drop flush: OK\n\
         Lines: OK\n\
         ReadToString: OK\n\
         IoCopy: OK\n\
         BufReader Seek: OK\n\
         BufWriter Seek: OK\n\
         Read edge cases: OK\n\
         Write edge cases: OK\n\
         Zero capacity: OK\n\
         Cleanup: OK",
    )?;

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test() {
        wince::message_box(&format!("Buffered I/O test failed:\n{}", error));
    }
}
