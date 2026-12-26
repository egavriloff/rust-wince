use alloc::string::String;

pub(super) fn quote(arg: &str, output: &mut String) {
    output.push('"');

    let mut slashes = 0;

    for ch in arg.chars() {
        match ch {
            '\\' => slashes += 1,
            '"' => {
                for _ in 0..slashes * 2 + 1 {
                    output.push('\\');
                }

                output.push('"');
                slashes = 0;
            }
            _ => {
                for _ in 0..slashes {
                    output.push('\\');
                }

                slashes = 0;
                output.push(ch);
            }
        }
    }

    for _ in 0..slashes * 2 {
        output.push('\\');
    }

    output.push('"');
}
