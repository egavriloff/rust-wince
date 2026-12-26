#[path = "../../../crates/wince/src/env/args.rs"]
mod parser;

pub fn test_parser() {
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
