//! Portable slice views for Rust I/O. No native scatter/gather ABI is implied.
use core::ops::{Deref, DerefMut};
#[derive(Clone, Copy, Debug)]
pub struct IoSlice<'a>(&'a [u8]);
#[derive(Debug)]
pub struct IoSliceMut<'a>(&'a mut [u8]);
impl<'a> IoSlice<'a> {
    pub const fn new(buf: &'a [u8]) -> Self {
        Self(buf)
    }
    pub fn advance(&mut self, n: usize) {
        self.0 = &self.0[n..]
    }
}
impl<'a> IoSliceMut<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self(buf)
    }
    pub fn advance(&mut self, n: usize) {
        assert!(n <= self.len());
        self.0 = &mut core::mem::take(&mut self.0)[n..]
    }
}
impl DerefMut for IoSliceMut<'_> {
    fn deref_mut(&mut self) -> &mut [u8] {
        self.0
    }
}
macro_rules! view {
    ($ty:ident) => {
        impl Deref for $ty<'_> {
            type Target = [u8];
            fn deref(&self) -> &[u8] {
                self.0
            }
        }
        impl $ty<'_> {
            /// Skips empty slices too. Panics when n exceeds the combined length.
            pub fn advance_slices(bufs: &mut &mut [Self], mut n: usize) {
                while let Some(buf) = bufs.first_mut() {
                    if n < buf.len() {
                        buf.advance(n);
                        return;
                    }
                    n -= buf.len();
                    *bufs = &mut core::mem::take(bufs)[1..];
                }
                assert_eq!(n, 0);
            }
        }
    };
}
view!(IoSlice);
view!(IoSliceMut);

pub(super) fn scatter(
    reader: &mut impl super::Read,
    bufs: &mut [IoSliceMut<'_>],
) -> super::Result<usize> {
    let mut total = 0;
    for buf in bufs {
        let n = reader.read(buf)?;
        total += n;
        if n < buf.len() {
            break;
        }
    }
    Ok(total)
}
pub(super) fn gather(writer: &mut impl super::Write, bufs: &[IoSlice<'_>]) -> super::Result<usize> {
    let mut total = 0;
    for buf in bufs {
        let n = match writer.write(buf) {
            Err(_) if total > 0 => break,
            result => result?,
        };
        total += n;
        if n < buf.len() {
            break;
        }
    }
    Ok(total)
}
