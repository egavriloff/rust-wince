mod error;
mod read;
mod write;

pub use error::{Error, ErrorKind};
pub use read::Read;
pub use write::Write;

pub type Result<T> = core::result::Result<T, Error>;
