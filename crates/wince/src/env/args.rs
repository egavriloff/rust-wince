use alloc::string::String;
use alloc::vec::Vec;

pub(super) fn parse(command: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = command.chars().peekable();

    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(' ' | '\t')) {
            chars.next();
        }

        if chars.peek().is_none() {
            break;
        }

        let mut arg = String::new();
        let mut quoted = false;

        while let Some(&ch) = chars.peek() {
            if !quoted && matches!(ch, ' ' | '\t') {
                break;
            }

            let mut slashes = 0;

            while chars.peek() == Some(&'\\') {
                chars.next();
                slashes += 1;
            }

            if chars.peek() == Some(&'"') {
                chars.next();

                for _ in 0..slashes / 2 {
                    arg.push('\\');
                }

                if slashes % 2 != 0 {
                    arg.push('"');
                } else if quoted && chars.peek() == Some(&'"') {
                    chars.next();
                    arg.push('"');
                } else {
                    quoted = !quoted;
                }
            } else {
                for _ in 0..slashes {
                    arg.push('\\');
                }

                match chars.peek() {
                    None => break,
                    Some(' ' | '\t') if !quoted => break,
                    _ => arg.push(chars.next().unwrap()),
                }
            }
        }

        args.push(arg);
    }

    args
}
