use std::fs;
use std::path::Path;

const IGNORED_DIRECTIVES: &[&str] = &[
    ".eabi_attribute",
    ".type",
    ".size",
    ".fnstart",
    ".fnend",
    ".cantunwind",
    ".ident",
    ".addrsig",
    ".save",
    ".setfp",
    ".pad",
    ".hidden",
    ".file",
    ".loc",
    ".personality",
];

pub fn convert(source: &str) -> Result<String, String> {
    let mut output = String::with_capacity(source.len());
    let mut skip_section = false;

    for line in source.lines() {
        let stripped = line.trim();

        if stripped.is_empty() {
            if !skip_section {
                output.push('\n');
            }
            continue;
        }

        let directive = stripped.split_whitespace().next().unwrap_or_default();

        if directive == ".handlerdata" {
            skip_section = true;
            continue;
        }

        if directive == ".section" {
            let section = stripped
                .strip_prefix(".section")
                .unwrap_or_default()
                .trim()
                .split(',')
                .next()
                .unwrap_or_default()
                .trim_matches('"');

            skip_section = false;

            if section.starts_with(".debug_") || section.starts_with(".note.") {
                skip_section = true;
                continue;
            }

            if section.starts_with(".text$") {
                output.push_str(line);
                output.push('\n');
                continue;
            }

            let mapped = if section.starts_with(".text") {
                "\t.text"
            } else if section.starts_with(".rodata") || section.starts_with(".data.rel.ro") {
                "\t.section .rdata,\"dr\""
            } else if section.starts_with(".data") {
                "\t.data"
            } else if section.starts_with(".bss") {
                "\t.bss"
            } else {
                return Err(format!("Unsupported section: {section}"));
            };

            output.push_str(mapped);
            output.push('\n');
            continue;
        }

        if matches!(directive, ".text" | ".data" | ".bss") {
            skip_section = false;
        }

        if skip_section || IGNORED_DIRECTIVES.contains(&directive) || directive.starts_with(".cfi_")
        {
            continue;
        }

        output.push_str(line);
        output.push('\n');
    }

    Ok(output)
}

pub fn convert_file(source: &Path, destination: &Path) -> Result<(), String> {
    let assembly = fs::read_to_string(source).map_err(|error| error.to_string())?;

    let converted = convert(&assembly)?;

    fs::write(destination, converted).map_err(|error| error.to_string())
}

pub fn convert_builtins(source: &str) -> Result<String, String> {
    let mut output = String::with_capacity(source.len());

    for line in source.lines() {
        let stripped = line.trim();

        if let Some(section) = stripped.strip_prefix(".section") {
            let name = section
                .trim()
                .split(',')
                .next()
                .unwrap_or_default()
                .trim_matches('"');

            if let Some(name) = name.strip_prefix(".text.") {
                output.push_str(&format!("\t.section .text${name},\"xr\"\n"));
                continue;
            }
        }

        if let Some(symbol) = stripped.strip_prefix(".weak") {
            output.push_str(&format!("\t.globl {}\n", symbol.trim()));
            continue;
        }

        if stripped.split_whitespace().eq(["muls", "r2,", "r2,", "r0"]) {
            output.push_str("\tmuls r2, r0, r2\n");
            continue;
        }

        output.push_str(line);
        output.push('\n');
    }

    convert(&output)
}
