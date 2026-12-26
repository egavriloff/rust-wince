use alloc::string::String;
use alloc::vec::Vec;

use super::{ErrorKind, Result};

pub trait Read {
    fn read_vectored(&mut self, bufs: &mut [super::IoSliceMut<'_>]) -> Result<usize> {
        self.read(
            bufs.iter_mut()
                .find(|b| !b.is_empty())
                .map_or(&mut [], |b| &mut **b),
        )
    }
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }
    fn bytes(self) -> super::Bytes<Self>
    where
        Self: Sized,
    {
        super::Bytes(self)
    }
    fn chain<R: Read>(self, next: R) -> super::Chain<Self, R>
    where
        Self: Sized,
    {
        super::Chain::new(self, next)
    }
    fn take(self, limit: u64) -> super::Take<Self>
    where
        Self: Sized,
    {
        super::Take::new(self, limit)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        let mut bytes = Vec::new();
        let result = self.read_to_end(&mut bytes);
        super::read::append_text(buf, &bytes, result)
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize>;

    fn read_exact(&mut self, mut buf: &mut [u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.read(buf) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => buf = &mut buf[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        Ok(())
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        let start = buf.len();
        let mut chunk = [0u8; 4096];

        loop {
            match self.read(&mut chunk) {
                Ok(0) => return Ok(buf.len() - start),
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

// Preserve a valid partial prefix on I/O failure. Invalid UTF-8 never
// modifies the caller's string and never masks a prior I/O error.
pub(super) fn append_text(buf: &mut String, bytes: &[u8], result: Result<usize>) -> Result<usize> {
    match core::str::from_utf8(bytes) {
        Ok(text) => {
            buf.push_str(text);
            result
        }
        Err(_) => result.and(Err(ErrorKind::InvalidData.into())),
    }
}
