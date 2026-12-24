mod buf_read;
mod buf_reader;
mod buf_writer;
mod copy;
mod error;
mod lines;
mod read;
mod seek;
mod write;

pub use error::{Error, ErrorKind};
pub use read::Read;
pub use seek::{Seek, SeekFrom};
pub use write::Write;

pub type Result<T> = core::result::Result<T, Error>;

pub use buf_read::BufRead;

pub use buf_reader::BufReader;

pub use buf_writer::BufWriter;

pub use lines::Lines;

pub use copy::copy;
