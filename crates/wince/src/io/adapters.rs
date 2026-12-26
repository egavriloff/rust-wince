use super::{BufRead, ErrorKind, Read, Result};
use alloc::vec::Vec;

#[derive(Debug)]
pub struct Bytes<R>(pub(super) R);
impl<R: Read> Iterator for Bytes<R> {
    type Item = Result<u8>;
    fn next(&mut self) -> Option<Self::Item> {
        let mut byte = [0];
        loop {
            match self.0.read(&mut byte) {
                Ok(0) => return None,
                Ok(_) => return Some(Ok(byte[0])),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

#[derive(Debug)]
pub struct Split<R>(pub(super) R, pub(super) u8);
impl<R: BufRead> Iterator for Split<R> {
    type Item = Result<Vec<u8>>;
    fn next(&mut self) -> Option<Self::Item> {
        let mut bytes = Vec::new();
        match self.0.read_until(self.1, &mut bytes) {
            Ok(0) => None,
            Ok(_) => {
                if bytes.last() == Some(&self.1) {
                    bytes.pop();
                }
                Some(Ok(bytes))
            }
            Err(e) => Some(Err(e)),
        }
    }
}

#[derive(Debug)]
pub struct Chain<A, B> {
    first: A,
    second: B,
    done: bool,
}
impl<A, B> Chain<A, B> {
    pub(super) fn new(first: A, second: B) -> Self {
        Self {
            first,
            second,
            done: false,
        }
    }
    pub fn get_ref(&self) -> (&A, &B) {
        (&self.first, &self.second)
    }
    pub fn get_mut(&mut self) -> (&mut A, &mut B) {
        (&mut self.first, &mut self.second)
    }
    pub fn into_inner(self) -> (A, B) {
        (self.first, self.second)
    }
}
impl<A: Read, B: Read> Read for Chain<A, B> {
    fn read_vectored(&mut self, bufs: &mut [super::IoSliceMut<'_>]) -> Result<usize> {
        if !self.done {
            let n = self.first.read_vectored(bufs)?;
            if n != 0 || bufs.iter().all(|b| b.is_empty()) {
                return Ok(n);
            }
            self.done = true;
        }
        self.second.read_vectored(bufs)
    }
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        let start = buf.len();
        if !self.done {
            self.first.read_to_end(buf)?;
            self.done = true;
        }
        self.second.read_to_end(buf)?;
        Ok(buf.len() - start)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if !self.done {
            let n = self.first.read(buf)?;
            if n != 0 || buf.is_empty() {
                return Ok(n);
            }
            self.done = true;
        }
        self.second.read(buf)
    }
}
impl<A: BufRead, B: BufRead> BufRead for Chain<A, B> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if !self.done {
            let bytes = self.first.fill_buf()?;
            if !bytes.is_empty() {
                return Ok(bytes);
            }
            self.done = true;
        }
        self.second.fill_buf()
    }
    fn consume(&mut self, n: usize) {
        if self.done {
            self.second.consume(n)
        } else {
            self.first.consume(n)
        }
    }
}

#[derive(Debug)]
pub struct Take<R> {
    inner: R,
    limit: u64,
}
impl<R> Take<R> {
    pub(super) fn new(inner: R, limit: u64) -> Self {
        Self { inner, limit }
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
    pub fn limit(&self) -> u64 {
        self.limit
    }
    pub fn set_limit(&mut self, n: u64) {
        self.limit = n
    }
}
impl<R: Read> Read for Take<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if self.limit == 0 {
            return Ok(0);
        }
        let max = self.limit.min(buf.len() as u64) as usize;
        let n = self.inner.read(&mut buf[..max])?;
        assert!(n <= max);
        self.limit -= n as u64;
        Ok(n)
    }
}
impl<R: BufRead> BufRead for Take<R> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if self.limit == 0 {
            return Ok(&[]);
        }
        let bytes = self.inner.fill_buf()?;
        Ok(&bytes[..self.limit.min(bytes.len() as u64) as usize])
    }
    fn consume(&mut self, n: usize) {
        let n = self.limit.min(n as u64);
        self.limit -= n;
        self.inner.consume(n as usize)
    }
}
