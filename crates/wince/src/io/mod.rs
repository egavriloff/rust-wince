mod error;
mod read;
mod seek;
mod write;

pub use error::{Error, ErrorKind};
pub use read::Read;
pub use seek::{Seek, SeekFrom};
pub use write::Write;

pub type Result<T> = core::result::Result<T, Error>;
