#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::fmt::Write;

use wince::io::Result;

fn test() -> Result<()> {
    let mut report = String::new();

    for index in 1..=100 {
        let _ = writeln!(report, "Test {:03}: OK — Проверка", index,);
    }

    wince::text_dialog("Test results", &report)?;
    wince::text_dialog("Second dialog", "All tests passed!")?;

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test() {
        wince::message_box(&format!("Dialog test failed:\n{}", error,));
    }
}
