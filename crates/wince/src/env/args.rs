const SPACE: u16 = 32;
const TAB: u16 = 9;
const SLASH: u16 = 92;
const QUOTE: u16 = 34;
use alloc::vec::Vec;

pub(crate) fn parse(command: &[u16]) -> Vec<Vec<u16>> {
    let mut args = Vec::new();
    let mut chars = command.iter().copied().peekable();

    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(&SPACE | &TAB)) {
            chars.next();
        }

        if chars.peek().is_none() {
            break;
        }

        let mut arg = Vec::new();
        let mut quoted = false;

        while let Some(&ch) = chars.peek() {
            if !quoted && matches!(ch, SPACE | TAB) {
                break;
            }

            let mut slashes = 0;

            while chars.peek() == Some(&SLASH) {
                chars.next();
                slashes += 1;
            }

            if chars.peek() == Some(&QUOTE) {
                chars.next();

                for _ in 0..slashes / 2 {
                    arg.push(SLASH);
                }

                if slashes % 2 != 0 {
                    arg.push(QUOTE);
                } else if quoted && chars.peek() == Some(&QUOTE) {
                    chars.next();
                    arg.push(QUOTE);
                } else {
                    quoted = !quoted;
                }
            } else {
                for _ in 0..slashes {
                    arg.push(SLASH);
                }

                match chars.peek() {
                    None => break,
                    Some(&SPACE | &TAB) if !quoted => break,
                    _ => arg.push(chars.next().unwrap()),
                }
            }
        }

        args.push(arg);
    }

    args
}
