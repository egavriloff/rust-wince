#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

use alloc::format;
use wince::process::Command;

#[wince::main]
fn main() {
    let result = Command::new(r"\Storage Card\env-wince.exe")
        .args([
            "hello",
            "hello world",
            "Привет мир",
            "",
            "a\"b",
            "\\Storage Card\\",
        ])
        .spawn();

    let mut child = match result {
        Ok(child) => child,
        Err(error) => {
            wince::message_box(&format!("Spawn error: {}", error));
            return;
        }
    };

    assert!(child.try_wait().unwrap().is_none());

    assert!(Command::new("").spawn().is_err());

    assert!(Command::new(r"\missing-rust-wince.exe").spawn().is_err());

    assert!(
        Command::new(r"\Storage Card\env-wince.exe")
            .arg("a\0b")
            .spawn()
            .is_err()
    );

    let id = child.id();

    let report = match child.wait() {
        Ok(status) => format!(
            "Process ID: {}\nExit code: {:?}\nSuccess: {}",
            id,
            status.code(),
            status.success()
        ),
        Err(error) => format!("Wait error: {}", error),
    };

    let status = child.wait().unwrap();

    assert!(status.success());
    assert_eq!(status.code(), Some(0));
    assert_eq!(child.try_wait().unwrap(), Some(status));

    let report = format!("{}\\n\\nAll process tests passed!", report);

    wince::text_dialog("Process result", &report).unwrap();
}
