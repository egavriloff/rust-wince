use super::{BufRead, IoSlice, IoSliceMut, Read, Result, Seek, SeekFrom, Write, slices};
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default)]
pub struct Empty;
pub const fn empty() -> Empty {
    Empty
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Sink;
pub const fn sink() -> Sink {
    Sink
}
#[derive(Clone, Copy, Debug)]
pub struct Repeat(u8);
pub const fn repeat(byte: u8) -> Repeat {
    Repeat(byte)
}
impl Read for Repeat {
    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        slices::scatter(self, bufs)
    }
    fn read_to_end(&mut self, _: &mut Vec<u8>) -> Result<usize> {
        Err(super::ErrorKind::OutOfMemory.into())
    }
    fn read_to_string(&mut self, _: &mut alloc::string::String) -> Result<usize> {
        Err(super::ErrorKind::OutOfMemory.into())
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        buf.fill(self.0);
        Ok(buf.len())
    }
}
impl Read for Empty {
    fn read(&mut self, _: &mut [u8]) -> Result<usize> {
        Ok(0)
    }
}
impl BufRead for Empty {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        Ok(&[])
    }
    fn consume(&mut self, _: usize) {}
}
impl Seek for Empty {
    fn seek(&mut self, _: SeekFrom) -> Result<u64> {
        Ok(0)
    }
}
macro_rules! discard {
    ($ty:ty) => {
        impl Write for $ty {
            fn write(&mut self, buf: &[u8]) -> Result<usize> {
                Ok(buf.len())
            }
            fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
                Ok(bufs.iter().map(|b| b.len()).sum())
            }
            fn write_fmt(&mut self, _: core::fmt::Arguments<'_>) -> Result<()> {
                Ok(())
            }
            fn flush(&mut self) -> Result<()> {
                Ok(())
            }
        }
    };
}
discard!(Empty);
discard!(Sink);
discard!(&Empty);
discard!(&Sink);

impl<R: Read + ?Sized> Read for &mut R {
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        (**self).read_to_end(buf)
    }
    fn read_to_string(&mut self, buf: &mut alloc::string::String) -> Result<usize> {
        (**self).read_to_string(buf)
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (**self).read(buf)
    }
    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        (**self).read_vectored(bufs)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        (**self).read_exact(buf)
    }
}
impl<R: BufRead + ?Sized> BufRead for &mut R {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        (**self).fill_buf()
    }
    fn consume(&mut self, n: usize) {
        (**self).consume(n)
    }
}
impl<W: Write + ?Sized> Write for &mut W {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (**self).write(buf)
    }
    fn flush(&mut self) -> Result<()> {
        (**self).flush()
    }
    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        (**self).write_vectored(bufs)
    }
    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        (**self).write_all(buf)
    }
    fn write_fmt(&mut self, args: core::fmt::Arguments<'_>) -> Result<()> {
        (**self).write_fmt(args)
    }
}
impl<S: Seek + ?Sized> Seek for &mut S {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        (**self).seek(pos)
    }
    fn stream_position(&mut self) -> Result<u64> {
        (**self).stream_position()
    }
    fn seek_relative(&mut self, n: i64) -> Result<()> {
        (**self).seek_relative(n)
    }
}
impl Read for &[u8] {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let n = self.len().min(buf.len());
        buf[..n].copy_from_slice(&self[..n]);
        *self = &self[n..];
        Ok(n)
    }
    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        slices::scatter(self, bufs)
    }
}
impl BufRead for &[u8] {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        Ok(self)
    }
    fn consume(&mut self, n: usize) {
        *self = &self[n..]
    }
}
impl Write for &mut [u8] {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let n = self.len().min(buf.len());
        let (head, tail) = core::mem::take(self).split_at_mut(n);
        head.copy_from_slice(&buf[..n]);
        *self = tail;
        Ok(n)
    }
    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        slices::gather(self, bufs)
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
impl Write for Vec<u8> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        slices::gather(self, bufs)
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
