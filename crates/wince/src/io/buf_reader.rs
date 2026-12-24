use alloc::vec;
use alloc::vec::Vec;

use super::{BufRead, Read, Result};

const DEFAULT_BUF_SIZE: usize = 8 * 1024;

pub struct BufReader<R> {
    inner: R,
    buf: Vec<u8>,
    pos: usize,
    cap: usize,
}

impl<R: Read> BufReader<R> {
    pub fn new(inner: R) -> Self {
        Self::with_capacity(DEFAULT_BUF_SIZE, inner)
    }

    /// Creates a buffered reader with the specified capacity.
    ///
    /// A zero capacity allows direct reads, but `fill_buf`
    /// returns an empty slice and line-based reads report EOF.
    pub fn with_capacity(capacity: usize, inner: R) -> Self {
        Self {
            inner,
            buf: vec![0; capacity],
            pos: 0,
            cap: 0,
        }
    }

    pub fn get_ref(&self) -> &R {
        &self.inner
    }

    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    pub fn into_inner(self) -> R {
        self.inner
    }

    pub fn buffer(&self) -> &[u8] {
        &self.buf[self.pos..self.cap]
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }
}

impl<R: Read> Read for BufReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        if self.pos == self.cap && buf.len() >= self.buf.len() {
            return self.inner.read(buf);
        }

        let available = self.fill_buf()?;
        let count = available.len().min(buf.len());

        buf[..count].copy_from_slice(&available[..count]);

        self.consume(count);

        Ok(count)
    }
}

impl<R: Read> BufRead for BufReader<R> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if self.pos == self.cap {
            self.pos = 0;
            self.cap = 0;
            self.cap = self.inner.read(&mut self.buf)?;
        }

        Ok(self.buffer())
    }

    fn consume(&mut self, amount: usize) {
        self.pos += amount.min(self.cap - self.pos);
    }
}

impl<R: Read + super::Seek> super::Seek for BufReader<R> {
    fn seek(&mut self, pos: super::SeekFrom) -> Result<u64> {
        use super::SeekFrom;

        let pos = match pos {
            SeekFrom::Current(offset) => {
                let unread = (self.cap - self.pos) as i64;

                match offset.checked_sub(unread) {
                    Some(offset) => SeekFrom::Current(offset),
                    None => {
                        self.inner.seek(SeekFrom::Current(-unread))?;
                        self.pos = 0;
                        self.cap = 0;

                        SeekFrom::Current(offset)
                    }
                }
            }
            other => other,
        };

        let position = self.inner.seek(pos)?;

        self.pos = 0;
        self.cap = 0;

        Ok(position)
    }

    fn stream_position(&mut self) -> Result<u64> {
        let position = self.inner.stream_position()?;
        let unread = (self.cap - self.pos) as u64;

        position
            .checked_sub(unread)
            .ok_or_else(|| super::ErrorKind::InvalidData.into())
    }
}
