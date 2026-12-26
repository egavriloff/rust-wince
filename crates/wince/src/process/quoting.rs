use crate::ffi::OsStr;
use alloc::vec::Vec;
const SLASH: u16 = 92;
const QUOTE: u16 = 34;

pub(super) fn quote(arg: &OsStr, output: &mut Vec<u16>) {
    output.push(QUOTE);

    let mut slashes = 0usize;

    for ch in arg.encode_wide() {
        match ch {
            SLASH => slashes += 1,
            QUOTE => {
                for _ in 0..slashes * 2 + 1 {
                    output.push(SLASH);
                }

                output.push(QUOTE);
                slashes = 0;
            }
            _ => {
                for _ in 0..slashes {
                    output.push(SLASH);
                }

                slashes = 0;
                output.push(ch);
            }
        }
    }

    for _ in 0..slashes * 2 {
        output.push(SLASH);
    }

    output.push(QUOTE);
}
