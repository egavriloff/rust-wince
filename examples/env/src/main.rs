#![no_std]

extern crate alloc;

use alloc::format;
use core::fmt::Write;
use wince::env;

#[path = "../../../crates/wince/src/env/args.rs"]
mod parser;

fn test_parser() {
    assert!(parser::parse("").is_empty());
    assert!(parser::parse(" \t ").is_empty());

    assert_eq!(parser::parse("one two"), ["one", "two"]);
    assert_eq!(parser::parse("one\ttwo"), ["one", "two"]);

    assert_eq!(
        parser::parse(r#""hello world" test"#),
        ["hello world", "test"]
    );

    assert_eq!(parser::parse(r#""""#), [""]);
    assert_eq!(parser::parse(r#"a "" b"#), ["a", "", "b"]);

    assert_eq!(parser::parse(r#""Привет мир" 😀"#), ["Привет мир", "😀"]);

    assert_eq!(
        parser::parse(r#""\Storage Card\file.txt""#),
        [r"\Storage Card\file.txt"]
    );

    assert_eq!(parser::parse(r#"a\"b"#), ["a\"b"]);
    assert_eq!(parser::parse(r#""a\\""#), ["a\\"]);
    assert_eq!(parser::parse(r#"ab"cd ef"gh"#), ["abcd efgh"]);
    assert_eq!(parser::parse(r#""unfinished"#), ["unfinished"]);
}

#[wince::main]
fn main() {
    test_parser();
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
