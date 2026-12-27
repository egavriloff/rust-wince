#![cfg_attr(target_arch = "arm", no_std)]
#![no_main]

extern crate alloc;

mod system_time;

use alloc::format;

use wince::io::{ErrorKind, Result};
mod checks;
fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let elapsed = checks::instant()?;
    let report = format!(
        "Instant tests: OK\n\n\
         Monotonic clock: OK\n\
         Elapsed: {} ms\n\
         DurationSince: OK\n\
         Arithmetic: OK\n\
         Checked operations: OK\n\
         Saturating operations: OK\n\
         Assignment operators: OK",
        elapsed.as_millis(),
    );

    wince::text_dialog("Time tests", &report)?;

    Ok(())
}

#[wince::main]
fn main() {
    if let Err(error) = test().and_then(|_| system_time::test()) {
        wince::message_box(&format!("Time test failed:\n{}", error,));
    }
}
