use super::{BufWriter, IntoInnerError, Result, Write};

/// Sends complete LF-terminated lines to the inner writer. Call flush to
/// drain a partial line and propagate the inner flush result.
#[derive(Debug)]
pub struct LineWriter<W: Write>(BufWriter<W>);
impl<W: Write> LineWriter<W> {
    pub fn new(inner: W) -> Self {
        Self::with_capacity(1024, inner)
    }
    pub fn with_capacity(capacity: usize, inner: W) -> Self {
        Self(BufWriter::with_capacity(capacity, inner))
    }
    pub fn get_ref(&self) -> &W {
        self.0.get_ref()
    }
    pub fn get_mut(&mut self) -> &mut W {
        self.0.get_mut()
    }
    pub fn into_inner(self) -> core::result::Result<W, IntoInnerError<Self>> {
        self.0
            .into_inner()
            .map_err(|IntoInnerError(w, e)| IntoInnerError(Self(w), e))
    }
}
impl<W: Write> Write for LineWriter<W> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let Some(last) = buf.iter().rposition(|&b| b == b'\n') else {
            return self.0.write(buf);
        };
        self.0.flush_buf()?;
        let (lines, tail) = buf.split_at(last + 1);
        let n = self.get_mut().write(lines)?;
        // Once the inner writer accepts bytes we must return progress, even
        // if sending a large tail separately would have failed.
        if n < lines.len() || tail.len() >= self.0.capacity() {
            return Ok(n);
        }
        Ok(n + self.0.write(tail)?)
    }
    fn flush(&mut self) -> Result<()> {
        self.0.flush()
    }
}
