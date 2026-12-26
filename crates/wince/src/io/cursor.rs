use super::{BufRead, ErrorKind, IoSlice, IoSliceMut, Read, Result, Seek, SeekFrom, Write, slices};
use alloc::{boxed::Box, vec::Vec};

/// In-memory stream. Vector writes grow and zero-fill gaps, other buffers are fixed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor<T> {
    inner: T,
    pos: u64,
}
impl<T> Cursor<T> {
    pub const fn new(inner: T) -> Self {
        Self { inner, pos: 0 }
    }
    pub const fn position(&self) -> u64 {
        self.pos
    }
    pub const fn set_position(&mut self, pos: u64) {
        self.pos = pos
    }
    pub const fn get_ref(&self) -> &T {
        &self.inner
    }
    pub const fn get_mut(&mut self) -> &mut T {
        &mut self.inner
    }
    pub fn into_inner(self) -> T {
        self.inner
    }
}
impl<T: AsRef<[u8]>> Cursor<T> {
    fn index(&self) -> usize {
        self.pos.min(self.inner.as_ref().len() as u64) as usize
    }
    pub fn split(&self) -> (&[u8], &[u8]) {
        self.inner.as_ref().split_at(self.index())
    }
}
impl<T: AsMut<[u8]>> Cursor<T> {
    pub fn split_mut(&mut self) -> (&mut [u8], &mut [u8]) {
        let buf = self.inner.as_mut();
        buf.split_at_mut(self.pos.min(buf.len() as u64) as usize)
    }
}
impl<T: AsRef<[u8]>> Seek for Cursor<T> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        self.pos = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => (self.inner.as_ref().len() as u64).checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        }
        .ok_or(ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
    fn stream_position(&mut self) -> Result<u64> {
        Ok(self.pos)
    }
}
impl<T: AsRef<[u8]>> Read for Cursor<T> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let n = Self::split(self).1.read(buf)?;
        self.pos += n as u64;
        Ok(n)
    }
    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        slices::scatter(self, bufs)
    }
}
impl<T: AsRef<[u8]>> BufRead for Cursor<T> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        Ok(Self::split(self).1)
    }
    fn consume(&mut self, n: usize) {
        self.pos += n as u64
    }
}
fn grow(vec: &mut Vec<u8>, pos: u64, len: usize) -> Result<()> {
    let end = usize::try_from(pos)
        .ok()
        .and_then(|p| p.checked_add(len))
        .filter(|&n| n <= isize::MAX as usize)
        .ok_or(ErrorKind::InvalidInput)?;
    if end > vec.len() {
        vec.try_reserve(end - vec.len())
            .map_err(|_| ErrorKind::OutOfMemory)?;
        vec.resize(end, 0);
    }
    Ok(())
}
macro_rules! cursor_write {
    ($($grow:ident)?) => {
        fn write(&mut self, buf: &[u8]) -> Result<usize> {
            $($grow(&mut self.inner, self.pos, buf.len())?;)?
            let n = self.split_mut().1.write(buf)?;
            self.pos += n as u64;
            Ok(n)
        }
        fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
            slices::gather(self, bufs)
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }
}
impl Write for Cursor<Vec<u8>> {
    cursor_write!(grow);
}
impl Write for Cursor<&mut Vec<u8>> {
    cursor_write!(grow);
}
impl Write for Cursor<&mut [u8]> {
    cursor_write!();
}
impl Write for Cursor<Box<[u8]>> {
    cursor_write!();
}
impl<const N: usize> Write for Cursor<[u8; N]> {
    cursor_write!();
}
impl<const N: usize> Write for Cursor<&mut [u8; N]> {
    cursor_write!();
}
