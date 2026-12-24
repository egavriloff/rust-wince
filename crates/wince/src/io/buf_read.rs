use alloc::string::String;
use alloc::vec::Vec;

use super::{ErrorKind, Read, Result};

pub trait BufRead: Read {
    fn lines(self) -> super::Lines<Self>
    where
        Self: Sized,
    {
        super::Lines { inner: self }
    }

    fn fill_buf(&mut self) -> Result<&[u8]>;

    fn consume(&mut self, amount: usize);

    fn read_until(&mut self, delimiter: u8, buf: &mut Vec<u8>) -> Result<usize> {
        let mut total = 0;

        loop {
            let available = match self.fill_buf() {
                Ok(available) => available,
                Err(error) if error.kind() == ErrorKind::Interrupted => {
                    continue;
                }
                Err(error) => return Err(error),
            };

            if available.is_empty() {
                return Ok(total);
            }

            let position = available.iter().position(|&byte| byte == delimiter);

            let used = match position {
                Some(index) => index + 1,
                None => available.len(),
            };

            buf.extend_from_slice(&available[..used]);

            self.consume(used);
            total += used;

            if position.is_some() {
                return Ok(total);
            }
        }
    }

    fn read_line(&mut self, buf: &mut String) -> Result<usize> {
        let mut bytes = Vec::new();
        let count = self.read_until(b'\n', &mut bytes)?;

        let text = core::str::from_utf8(&bytes).map_err(|_| ErrorKind::InvalidData)?;

        buf.push_str(text);

        Ok(count)
    }
}
