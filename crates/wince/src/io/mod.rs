mod error;

pub use error::{Error, ErrorKind};

pub type Result<T> = core::result::Result<T, Error>;
