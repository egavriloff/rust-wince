#![cfg_attr(target_arch = "arm", no_std)]

extern crate alloc;

use alloc::format;
use core::fmt::Write;
use wince::env;

mod checks;
#[wince::main]
fn main() {
    checks::test_parser();
    let exe = env::current_exe().unwrap();
    let temp = env::temp_dir().unwrap();
    let raw = env::raw_command_line().unwrap();

    let mut report = format!(
        "Parser tests: OK\n\nExecutable:\n{}\n\nTemp directory:\n{}\n\nRaw command line: [{}]\n\nArguments:\n",
        exe.as_path().as_str(),
        temp.as_path().as_str(),
        raw
    );

    for (index, arg) in env::args().unwrap().enumerate() {
        writeln!(report, "argv[{}]: [{}]", index, arg).unwrap();
    }

    wince::text_dialog("Environment", &report).unwrap();
}
