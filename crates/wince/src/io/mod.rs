//! Synchronous byte streams. Vectored defaults call the scalar operation on
//! the first nonempty slice or an empty slice. Files use this fallback.
//! Use write_all for complete output and flush before syncing a file. Drop
//! cannot report write failures. Recover pending bytes with BufWriter::into_parts.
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

mod adapters;
mod cursor;
mod line_writer;
mod slices;
mod util;
pub use adapters::{Bytes, Chain, Split, Take};
pub use buf_writer::{IntoInnerError, WriterPanicked};
pub use cursor::Cursor;
pub use line_writer::LineWriter;
pub use slices::{IoSlice, IoSliceMut};
pub use util::{Empty, Repeat, Sink, empty, repeat, sink};

pub mod prelude {
    pub use super::{BufRead, Read, Seek, Write};
}
pub fn read_to_string<R: Read>(mut reader: R) -> Result<alloc::string::String> {
    let mut text = alloc::string::String::new();
    reader.read_to_string(&mut text)?;
    Ok(text)
}
