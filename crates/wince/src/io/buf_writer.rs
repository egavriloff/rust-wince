use alloc::vec::Vec;

use super::{ErrorKind, Result, Write};

const DEFAULT_BUF_SIZE: usize = 8 * 1024;

pub struct BufWriter<W: Write> {
    inner: W,
    buf: Vec<u8>,
}

impl<W: Write> BufWriter<W> {
    pub fn new(inner: W) -> Self {
        Self::with_capacity(DEFAULT_BUF_SIZE, inner)
    }

    pub fn with_capacity(capacity: usize, inner: W) -> Self {
        Self {
            inner,
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn get_ref(&self) -> &W {
        &self.inner
    }

    pub fn get_mut(&mut self) -> &mut W {
        &mut self.inner
    }

    pub fn buffer(&self) -> &[u8] {
        &self.buf
    }

    pub fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    fn flush_buf(&mut self) -> Result<()> {
        let mut written = 0;

        let result = loop {
            if written == self.buf.len() {
                break Ok(());
            }

            match self.inner.write(&self.buf[written..]) {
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
            return self.inner.write(buf);
        }

        self.buf.extend_from_slice(buf);

        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<()> {
        self.flush_buf()?;
        self.inner.flush()
    }
}

impl<W: Write> Drop for BufWriter<W> {
    fn drop(&mut self) {
        let _ = self.flush_buf();
    }
}

impl<W: Write + super::Seek> super::Seek for BufWriter<W> {
    fn seek(&mut self, pos: super::SeekFrom) -> Result<u64> {
        self.flush_buf()?;
        self.inner.seek(pos)
    }
}
