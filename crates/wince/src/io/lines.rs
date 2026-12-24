use alloc::string::String;

use super::{BufRead, Result};

pub struct Lines<B> {
    pub(super) inner: B,
}

impl<B: BufRead> Iterator for Lines<B> {
    type Item = Result<String>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut line = String::new();

        match self.inner.read_line(&mut line) {
            Ok(0) => None,
            Ok(_) => {
                if line.ends_with('\n') {
                    line.pop();

                    if line.ends_with('\r') {
                        line.pop();
                    }
                }

                Some(Ok(line))
            }
            Err(error) => Some(Err(error)),
        }
    }
}
