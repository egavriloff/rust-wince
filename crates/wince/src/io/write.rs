use super::{ErrorKind, Result};

pub trait Write {
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }
    fn write_vectored(&mut self, bufs: &[super::IoSlice<'_>]) -> Result<usize> {
        self.write(bufs.iter().find(|b| !b.is_empty()).map_or(&[], |b| &**b))
    }
    fn write_fmt(&mut self, args: core::fmt::Arguments<'_>) -> Result<()> {
        use core::fmt;
        struct Adapter<'a, W: ?Sized>(&'a mut W, Result<()>);
        impl<W: Write + ?Sized> fmt::Write for Adapter<'_, W> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.1 = self.0.write_all(s.as_bytes());
                self.1.map_err(|_| fmt::Error)
            }
        }
        let mut adapter = Adapter(self, Ok(()));
        if fmt::write(&mut adapter, args).is_err() {
            adapter.1?;
            panic!("formatter returned an error without an I/O failure")
        }
        Ok(())
    }

    fn write(&mut self, buf: &[u8]) -> Result<usize>;

    fn flush(&mut self) -> Result<()>;

    fn write_all(&mut self, mut buf: &[u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.write(buf) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => buf = &buf[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        Ok(())
    }
}
