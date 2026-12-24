#!/usr/bin/env python3

import argparse
import re
from pathlib import Path


IGNORED_DIRECTIVES = {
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
}


def convert_assembly(source: str) -> str:
    output = []
    skip_section = False

    for line in source.splitlines():
        stripped = line.strip()

        if not stripped:
            if not skip_section:
                output.append(line)
            continue

        directive = stripped.split(maxsplit=1)[0]

        if directive == ".handlerdata":
            skip_section = True
            continue

        if directive == ".section":
            section = stripped.split(maxsplit=1)[1]
            section = section.split(",", 1)[0].strip('"')

            skip_section = False

            if section.startswith((".debug_", ".note.")):
                skip_section = True
                continue

            if section.startswith(".text"):
                output.append("\t.text")

            elif section.startswith((".rodata", ".data.rel.ro")):
                output.append('\t.section .rdata,"dr"')

            elif section.startswith(".data"):
                output.append("\t.data")

            elif section.startswith(".bss"):
                output.append("\t.bss")

            else:
                raise ValueError(f"Unsupported section: {section}")

            continue

        if directive in {".text", ".data", ".bss"}:
            skip_section = False
            output.append(line)
            continue

        if skip_section:
            continue

        if directive in IGNORED_DIRECTIVES:
            continue

        if directive.startswith(".cfi_"):
            continue

        output.append(line)

    return "\n".join(output) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Convert ARM ELF assembly to Windows CE COFF assembly"
    )

    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)

    args = parser.parse_args()

    source = args.source.read_text(encoding="utf-8")
    converted = convert_assembly(source)

    args.output.write_text(converted, encoding="utf-8")


if __name__ == "__main__":
    main()
