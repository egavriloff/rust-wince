mod path;
mod path_buf;

pub use path::Path;
pub use path_buf::PathBuf;

pub const MAIN_SEPARATOR: char = '\\';
pub const MAIN_SEPARATOR_STR: &str = "\\";

pub fn is_separator(c: char) -> bool {
    c == '\\' || c == '/'
}
