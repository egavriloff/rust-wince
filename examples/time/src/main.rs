#![no_std]
#![no_main]

extern crate alloc;

mod system_time;

use alloc::format;

use wince::io::{ErrorKind, Result};
use wince::thread;
use wince::time::{Duration, Instant};

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ErrorKind::InvalidData.into())
    }
}

fn test() -> Result<()> {
    let start = Instant::now();

    thread::yield_now();
    thread::sleep(Duration::from_secs(1));

    let end = Instant::now();
    let elapsed = end.duration_since(start);

    check(end >= start)?;
    check(elapsed >= Duration::from_millis(900))?;
    check(start.elapsed() >= elapsed)?;

    check(end - start == elapsed)?;
    check(start + elapsed == end)?;
    check(end - elapsed == start)?;

    check(start.checked_duration_since(end).is_none())?;
    check(start.duration_since(end) == Duration::ZERO)?;
    check(start.saturating_duration_since(end) == Duration::ZERO)?;

    let offset = Duration::from_secs(5);

    check(start.checked_add(offset) == Some(start + offset))?;
    check((start + offset).checked_sub(offset) == Some(start))?;

    let mut instant = start;

    instant += offset;
    check(instant == start + offset)?;

    instant -= offset;
    check(instant == start)?;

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
