#!/usr/bin/env python3
"""Inspect and replace payloads in single-volume, uncompressed Windows CE CABs."""

import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET


HEADER = struct.Struct("<4s5IBB5H")
FOLDER = struct.Struct("<IHH")
FILE = struct.Struct("<IIHHHH")
BLOCK = struct.Struct("<IHH")
BLOCK_MAX = 32768
AUTHENTICODE_RESERVE = 4


def require(condition, message):
    if not condition:
        raise ValueError(message)


def checksum(data):
    """MS-CAB CFDATA checksum over the length words and uncompressed bytes."""
    aligned = len(data) & ~3
    value = int.from_bytes(data[aligned:], "big")
    for (word,) in struct.iter_unpack("<I", data[:aligned]):
        value ^= word
    return value


@dataclass
class Folder:
    table_offset: int
    reserve: bytes
    blocks: bytes
    stream: bytes
    count: int
    checksummed: bool


@dataclass
class Member:
    name: str
    table_offset: int
    folder: int
    start: int
    size: int
    date: int
    time: int
    attributes: int


class Cabinet:
    def __init__(self, data):
        require(len(data) >= HEADER.size, "Truncated cabinet header")
        (magic, r1, self.size, r2, table, r3, minor, major,
         folder_count, member_count, self.flags, self.set_id, self.index) = HEADER.unpack_from(data)
        require(magic == b"MSCF" and (major, minor) == (1, 3), "Expected MSCF 1.3")
        require(r1 == r2 == r3 == 0 and self.flags in (0, AUTHENTICODE_RESERVE)
                and self.index == 0, "Unsupported cabinet flags or volume")
        require(HEADER.size <= self.size <= len(data), "Invalid cabinet size")
        self.data = data
        self.signature_size = len(data) - self.size
        pos = HEADER.size
        folder_reserve = 0
        if self.flags == AUTHENTICODE_RESERVE:
            require(self.size >= 60, "Truncated reserve header")
            header_reserve, folder_reserve, block_reserve = struct.unpack_from("<HBB", data, pos)
            kind, offset, length = struct.unpack_from("<III", data, pos + 4)
            require(header_reserve == 20 and kind == 0x00100000 and not block_reserve,
                    "Unsupported header or data-block reserves")
            require((offset, length) == (self.size, self.signature_size),
                    "Inconsistent Authenticode bounds")
            pos = 60
        else:
            require(not self.signature_size, "Unexpected bytes after cabinet")
        stride = FOLDER.size + folder_reserve
        require(folder_count and pos + stride * folder_count == table <= self.size,
                "Invalid folder table")
        self.members = {}
        member_pos = table
        for _ in range(member_count):
            require(member_pos + FILE.size < self.size, "Truncated member table")
            size, start, folder, date, time, attrs = FILE.unpack_from(data, member_pos)
            end = data.find(b"\0", member_pos + FILE.size, self.size)
            require(end >= 0 and folder < folder_count, "Invalid member name or folder")
            name = data[member_pos + FILE.size:end].decode("ascii")
            require(re.fullmatch(r"[A-Za-z0-9_~.-]+", name) and not name.endswith(".")
                    and not re.fullmatch(r"(?i)(AUX|CON|NUL|PRN|COM[1-9]|LPT[1-9])", name.split(".", 1)[0]),
                    "Expected a safe flat ASCII member name")
            require(name.lower() not in self.members, "Duplicate member name")
            self.members[name.lower()] = Member(name, member_pos, folder, start, size, date, time, attrs)
            member_pos = end + 1
        self.table_end = member_pos
        self.folders = []
        end = member_pos
        for index in range(folder_count):
            entry = pos + index * stride
            start, count, compression = FOLDER.unpack_from(data, entry)
            require(start == end and count and compression == 0,
                    "Expected contiguous, uncompressed folder data")
            end = start
            chunks = []
            checksummed = False
            for _ in range(count):
                require(end + BLOCK.size <= self.size, "Truncated data block")
                expected, packed, unpacked = BLOCK.unpack_from(data, end)
                next_block = end + BLOCK.size + packed
                require(0 < packed == unpacked <= BLOCK_MAX and next_block <= self.size,
                        "Invalid uncompressed data block length")
                if expected:
                    require(checksum(data[end + 4:next_block]) == expected,
                            f"Data block checksum mismatch at {end:#x}")
                    checksummed = True
                chunks.append(data[end + BLOCK.size:next_block])
                end = next_block
            reserve = data[entry + FOLDER.size:entry + stride]
            self.folders.append(Folder(entry, reserve, data[start:end], b"".join(chunks), count, checksummed))
        require(end == self.size, "Unexpected data at end of cabinet body")
        for index, folder in enumerate(self.folders):
            end = 0
            for item in sorted((m for m in self.members.values() if m.folder == index), key=lambda m: m.start):
                require(item.start >= end, "Overlapping member ranges")
                end = item.start + item.size
            require(end <= len(folder.stream), "Member exceeds folder data")

    def payload(self, member):
        return self.folders[member.folder].stream[member.start:member.start + member.size]

    def inspect(self):
        def xml(element):
            return dict(tag=element.tag, attributes=element.attrib,
                        children=[xml(child) for child in element])
        details = dict(size=self.size, signature_size=self.signature_size,
                       flags=self.flags, set_id=self.set_id,
                       folders=[dict(blocks=f.count, reserve_hex=f.reserve.hex()) for f in self.folders],
                       members=[
                           dict(name=m.name, size=m.size, folder=m.folder, offset=m.start,
                                date=m.date, time=m.time, attributes=m.attributes,
                                sha256=hashlib.sha256(self.payload(m)).hexdigest())
                           for m in self.members.values()
                       ])
        setup = self.members.get("_setup.xml")
        if setup:
            data = self.payload(setup)
            require(b"<!DOCTYPE" not in data.upper().replace(b"\0", b""), "Installer XML has a DTD")
            details["installer_xml"] = xml(ET.fromstring(data))
        return details

    def replace(self, name, replacement):
        target = self.members[name.lower()]
        require(target.size and replacement, "Replacement requires nonempty members")
        source = self.folders[target.folder]
        end = target.start + target.size
        delta = len(replacement) - target.size
        out = bytearray(self.data[:self.table_end])
        struct.pack_into("<I", out, target.table_offset, len(replacement))
        for item in self.members.values():
            if item is not target and item.folder == target.folder and item.start >= end:
                struct.pack_into("<I", out, item.table_offset + 4, item.start + delta)
        for index, folder in enumerate(self.folders):
            struct.pack_into("<I", out, folder.table_offset, len(out))
            if index != target.folder:
                out.extend(folder.blocks)
                continue
            stream = source.stream[:target.start] + replacement + source.stream[end:]
            require(stream, "Replacing the entire folder with an empty file is unsupported")
            count = 0
            for at in range(0, len(stream), BLOCK_MAX):
                chunk = stream[at:at + BLOCK_MAX]
                data = struct.pack("<HH", len(chunk), len(chunk)) + chunk
                out.extend(struct.pack("<I", checksum(data) if source.checksummed else 0))
                out.extend(data)
                count += 1
            struct.pack_into("<H", out, folder.table_offset + 4, count)
        struct.pack_into("<I", out, 8, len(out))
        if self.flags & AUTHENTICODE_RESERVE:
            # Keep application reserves and mark the reserved CAB body unsigned.
            struct.pack_into("<II", out, 44, len(out), 0)
        return bytes(out)

    def verify_replacement(self, other, name, replacement):
        target = self.members[name.lower()]
        require((self.set_id, self.index) == (other.set_id, other.index)
                and (self.flags == other.flags or self.flags == 0 and other.flags == AUTHENTICODE_RESERVE)
                and list(self.members) == list(other.members), "Cabinet identity or member ordering changed")
        if self.flags & AUTHENTICODE_RESERVE:
            require(self.data[36:44] == other.data[36:44] and self.data[52:60] == other.data[52:60],
                    "Cabinet header reserves changed")
        require(len(self.folders) == len(other.folders), "Folder count changed")
        for index, (old, new) in enumerate(zip(self.folders, other.folders)):
            require(old.reserve == new.reserve, f"Folder {index} reserves changed")
            if index != target.folder:
                require(old.blocks == new.blocks, f"Unrelated folder {index} blocks changed")
            else:
                expected = old.stream[:target.start] + replacement + old.stream[target.start + target.size:]
                require(expected == new.stream, "Replacement folder contains other stream changes")
        delta = len(replacement) - target.size
        for key, old in self.members.items():
            new = other.members[key]
            start = old.start
            if old is not target and old.folder == target.folder and old.start >= target.start + target.size:
                start += delta
            require((old.name, old.folder, start, old.date, old.time, old.attributes)
                    == (new.name, new.folder, new.start, new.date, new.time, new.attributes),
                    f"Member metadata changed: {old.name}")
            expected = replacement if old is target else self.payload(old)
            require(new.size == len(expected) and other.payload(new) == expected,
                    f"Unexpected member bytes: {old.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ("inspect", "extract", "replace", "verify-replacement"):
        sub = commands.add_parser(command)
        sub.add_argument("cabinet", type=Path)
        if command in ("replace", "verify-replacement"):
            sub.add_argument("member")
            sub.add_argument("replacement", type=Path)
        if command != "inspect":
            sub.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        cab = Cabinet(args.cabinet.read_bytes())
        if args.command == "inspect":
            print(json.dumps(cab.inspect(), indent=2))
        elif args.command == "extract":
            args.output.mkdir()
            for item in cab.members.values():
                with (args.output / item.name).open("xb") as stream:
                    stream.write(cab.payload(item))
        elif args.command == "replace":
            replacement = args.replacement.read_bytes()
            data = cab.replace(args.member, replacement)
            cab.verify_replacement(Cabinet(data), args.member, replacement)
            with args.output.open("xb") as stream:
                stream.write(data)
        else:
            cab.verify_replacement(Cabinet(args.output.read_bytes()), args.member, args.replacement.read_bytes())
            print("Member replacement verified. Other payloads and installer metadata match.")
    except (ValueError, KeyError, OSError, ET.ParseError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
