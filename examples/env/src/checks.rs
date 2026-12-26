#[path = "../../../crates/wince/src/env/args.rs"]
mod parser;

fn parse(s: &str) -> alloc::vec::Vec<alloc::string::String> {
    parser::parse(&s.encode_utf16().collect::<alloc::vec::Vec<_>>())
        .into_iter()
        .map(|arg| alloc::string::String::from_utf16(&arg).unwrap())
        .collect()
}

pub fn test_parser() {
    assert!(parse("").is_empty());
    assert!(parse(" \t ").is_empty());

    assert_eq!(parse("one two"), ["one", "two"]);
    assert_eq!(parse("one\ttwo"), ["one", "two"]);

    assert_eq!(parse(r#""hello world" test"#), ["hello world", "test"]);

    assert_eq!(parse(r#""""#), [""]);
    assert_eq!(parse(r#"a "" b"#), ["a", "", "b"]);

    assert_eq!(parse(r#""Привет мир" 😀"#), ["Привет мир", "😀"]);

    assert_eq!(
        parse(r#""\Storage Card\file.txt""#),
        [r"\Storage Card\file.txt"]
    );

    assert_eq!(parse(r#"a\"b"#), ["a\"b"]);
    assert_eq!(parse(r#""a\\""#), ["a\\"]);
    assert_eq!(parse(r#"ab"cd ef"gh"#), ["abcd efgh"]);
    assert_eq!(parse(r#""unfinished"#), ["unfinished"]);
}
