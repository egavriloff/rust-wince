//! OsStr and OsString round-trip arbitrary UTF-16 through encode_wide and
//! from_wide. Length and capacity are encoded bytes. Unlike WideCStr and
//! WideCString, these types permit embedded zeros and have no terminator.
mod wide_c_str;
mod wide_c_string;

pub use wide_c_str::WideCStr;
pub use wide_c_string::WideCString;

mod os;
pub use os::{EncodeWide, OsStr, OsString};
