use alloc::string::String;

use wince::io::{ErrorKind, Read, Result};

struct PartialReader {
    data: &'static [u8],
    pos: usize,
    interrupted: bool,
}

impl PartialReader {
    fn new(data: &'static [u8]) -> Self {
        Self {
            data,
            pos: 0,
            interrupted: false,
        }
    }
}

impl Read for PartialReader {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        if !self.interrupted {
            self.interrupted = true;
            return Err(ErrorKind::Interrupted.into());
        }

        let count = buf.len().min(2).min(self.data.len() - self.pos);

        buf[..count].copy_from_slice(&self.data[self.pos..self.pos + count]);

        self.pos += count;

        Ok(count)
    }
}

pub fn test_read() -> Result<()> {
    use super::check;

    let mut reader = PartialReader::new(b"abcdef");
    let mut buf = [0u8; 6];

    reader.read_exact(&mut buf)?;
    check(&buf == b"abcdef")?;

    let mut reader = PartialReader::new(b"abc");
    let mut buf = [0u8; 4];

    let error = reader.read_exact(&mut buf).unwrap_err();
    check(error.kind() == ErrorKind::UnexpectedEof)?;

    let mut reader = PartialReader::new(b"abcdef");
    let mut text = String::from("Prefix: ");

    check(reader.read_to_string(&mut text)? == 6)?;
    check(text == "Prefix: abcdef")?;

    let mut reader = PartialReader::new(b"\xff\xfe");
    let mut text = String::from("Original");

    let error = reader.read_to_string(&mut text).unwrap_err();
    check(error.kind() == ErrorKind::InvalidData)?;
    check(text == "Original")?;

    Ok(())
}

use alloc::vec::Vec;
use wince::io::{BufWriter, Write};

struct PartialWriter {
    data: Vec<u8>,
    interrupted: bool,
    fail_after: Option<usize>,
    write_zero: bool,
}

impl PartialWriter {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            interrupted: false,
            fail_after: None,
            write_zero: false,
        }
    }
}

impl Write for PartialWriter {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() || self.write_zero {
            return Ok(0);
        }

        if !self.interrupted {
            self.interrupted = true;
            return Err(ErrorKind::Interrupted.into());
        }

        let mut count = buf.len().min(2);

        if let Some(limit) = self.fail_after {
            if self.data.len() >= limit {
                return Err(ErrorKind::StorageFull.into());
            }

            count = count.min(limit - self.data.len());
        }

        self.data.extend_from_slice(&buf[..count]);

        Ok(count)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

pub fn test_write() -> Result<()> {
    use super::check;

    let mut writer = PartialWriter::new();

    writer.write_all(b"abcdef")?;
    check(writer.data == b"abcdef")?;

    let mut writer = PartialWriter::new();
    writer.write_zero = true;

    let error = writer.write_all(b"abc").unwrap_err();
    check(error.kind() == ErrorKind::WriteZero)?;

    let mut inner = PartialWriter::new();
    inner.fail_after = Some(3);

    let mut writer = BufWriter::with_capacity(8, inner);

    writer.write_all(b"abcdef")?;
    check(writer.buffer() == b"abcdef")?;

    let error = writer.flush().unwrap_err();
    check(error.kind() == ErrorKind::StorageFull)?;

    check(writer.get_ref().data == b"abc")?;
    check(writer.buffer() == b"def")?;

    writer.get_mut().fail_after = None;
    writer.flush()?;

    check(writer.buffer().is_empty())?;
    check(writer.get_ref().data == b"abcdef")?;

    Ok(())
}

pub fn test_zero_capacity() -> Result<()> {
    use super::check;
    use wince::io::{BufRead, BufReader};

    let inner = PartialReader::new(b"abcdef");
    let mut reader = BufReader::with_capacity(0, inner);

    check(reader.capacity() == 0)?;

    let mut line = String::new();

    check(reader.read_line(&mut line)? == 0)?;
    check(line.is_empty())?;
    check(reader.fill_buf()?.is_empty())?;

    let mut bytes = [0u8; 6];

    reader.read_exact(&mut bytes)?;
    check(&bytes == b"abcdef")?;

    let inner = PartialWriter::new();
    let mut writer = BufWriter::with_capacity(0, inner);

    check(writer.capacity() == 0)?;

    writer.write_all(b"abcdef")?;

    check(writer.buffer().is_empty())?;
    check(writer.get_ref().data == b"abcdef")?;

    writer.flush()?;

    Ok(())
}
