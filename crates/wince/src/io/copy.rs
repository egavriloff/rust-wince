use super::{ErrorKind, Read, Result, Write};

const COPY_BUF_SIZE: usize = 8 * 1024;

pub fn copy<R: Read + ?Sized, W: Write + ?Sized>(reader: &mut R, writer: &mut W) -> Result<u64> {
    let mut buf = alloc::vec![0; COPY_BUF_SIZE];
    let mut total = 0u64;

    loop {
        let count = match reader.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {
                continue;
            }
            Err(error) => return Err(error),
        };

        writer.write_all(&buf[..count])?;

        total += count as u64;
    }
}
