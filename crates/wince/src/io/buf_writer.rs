use alloc::vec::Vec;

use super::{ErrorKind, Result, Write};

const DEFAULT_BUF_SIZE: usize = 8 * 1024;

#[derive(Debug)]
pub struct BufWriter<W: Write> {
    inner: Option<W>,
    panicked: bool,
    buf: Vec<u8>,
}

impl<W: Write> BufWriter<W> {
    pub fn new(inner: W) -> Self {
        Self::with_capacity(DEFAULT_BUF_SIZE, inner)
    }

    pub fn with_capacity(capacity: usize, inner: W) -> Self {
        Self {
            inner: Some(inner),
            panicked: false,
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn get_ref(&self) -> &W {
        self.inner.as_ref().unwrap()
    }

    pub fn get_mut(&mut self) -> &mut W {
        self.inner.as_mut().unwrap()
    }

    pub fn buffer(&self) -> &[u8] {
        &self.buf
    }

    pub fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    /// Drains pending bytes without calling the inner writer's flush.
    pub fn into_inner(mut self) -> core::result::Result<W, IntoInnerError<Self>> {
        if let Err(e) = self.flush_buf() {
            return Err(IntoInnerError(self, e));
        }
        Ok(self.inner.take().unwrap())
    }
    /// Disassemble without writing. After a panic some bytes may already have been written.
    pub fn into_parts(mut self) -> (W, core::result::Result<Vec<u8>, WriterPanicked>) {
        let buf = core::mem::take(&mut self.buf);
        (
            self.inner.take().unwrap(),
            if self.panicked {
                Err(WriterPanicked(buf))
            } else {
                Ok(buf)
            },
        )
    }
    pub(super) fn flush_buf(&mut self) -> Result<()> {
        let mut written = 0;

        let result = loop {
            if written == self.buf.len() {
                break Ok(());
            }

            self.panicked = true;
            let result = self.inner.as_mut().unwrap().write(&self.buf[written..]);
            self.panicked = false;
            match result {
                Ok(0) => {
                    break Err(ErrorKind::WriteZero.into());
                }
                Ok(count) => {
                    written += count;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {
                    continue;
                }
                Err(error) => break Err(error),
            }
        };

        self.buf.drain(..written);

        result
    }
}

impl<W: Write> Write for BufWriter<W> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        if buf.len() > self.capacity() - self.buf.len() {
            self.flush_buf()?;
        }

        if buf.len() >= self.capacity() {
            return self.get_mut().write(buf);
        }

        self.buf.extend_from_slice(buf);

        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<()> {
        self.flush_buf()?;
        self.get_mut().flush()
    }
}

impl<W: Write> Drop for BufWriter<W> {
    fn drop(&mut self) {
        if self.inner.is_some() && !self.panicked {
            let _ = self.flush_buf();
        }
    }
}

impl<W: Write + super::Seek> super::Seek for BufWriter<W> {
    fn seek(&mut self, pos: super::SeekFrom) -> Result<u64> {
        self.flush_buf()?;
        self.get_mut().seek(pos)
    }
}

#[derive(Debug)]
pub struct IntoInnerError<W>(pub(super) W, pub(super) super::Error);
impl<W> IntoInnerError<W> {
    pub fn error(&self) -> &super::Error {
        &self.1
    }
    pub fn into_error(self) -> super::Error {
        self.1
    }
    pub fn into_inner(self) -> W {
        self.0
    }
    pub fn into_parts(self) -> (super::Error, W) {
        (self.1, self.0)
    }
}
impl<W> From<IntoInnerError<W>> for super::Error {
    fn from(e: IntoInnerError<W>) -> Self {
        e.into_error()
    }
}
impl<W> core::fmt::Display for IntoInnerError<W> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.1.fmt(f)
    }
}
impl<W: core::fmt::Debug> core::error::Error for IntoInnerError<W> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        Some(&self.1)
    }
}

#[derive(Debug)]
pub struct WriterPanicked(Vec<u8>);
impl WriterPanicked {
    pub fn into_inner(self) -> Vec<u8> {
        self.0
    }
}
impl core::fmt::Display for WriterPanicked {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("writer panicked, buffered progress unknown")
    }
}
impl core::error::Error for WriterPanicked {}
