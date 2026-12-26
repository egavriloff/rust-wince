//! Lexical CE paths with a single root and two separators. Components skip
//! repeated separators and interior dots, retain a leading relative dot and
//! never resolve parent traversal. No drive letters or UNC prefixes.
//! Use as_os_str for lossless names and to_str for checked UTF-8.
mod path;
mod path_buf;

pub use path::Path;
pub use path_buf::PathBuf;

pub const MAIN_SEPARATOR: char = '\\';
pub const MAIN_SEPARATOR_STR: &str = "\\";

pub fn is_separator(c: char) -> bool {
    c == '\\' || c == '/'
}

mod components;
pub use components::{Ancestors, Component, Components, Iter, StripPrefixError};
fn sep(b: u8) -> bool {
    matches!(b, b'/' | b'\\')
}
