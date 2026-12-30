import importlib.util
from pathlib import Path
import struct
import unittest


spec = importlib.util.spec_from_file_location(
    "wince_cab", Path(__file__).resolve().parents[1] / "tools" / "wince-cab.py"
)
cab = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cab)


def fixture(reserved=True):
    xml = b'<wap-provisioningdoc><characteristic type="Install"/></wap-provisioningdoc>'
    extra = b"CE metadata" if reserved else b""
    fixed = 60 if reserved else 36
    table = fixed + 2 * (8 + len(extra))
    members = bytearray()
    for name, folder, start, size in [
        (b"payload.001", 0, 0, 3),
        (b"after.002", 0, 3, 5),
        (b"_setup.xml", 1, 0, len(xml)),
    ]:
        members.extend(cab.FILE.pack(size, start, folder, 123, 456, 0x20) + name + b"\0")

    def block(payload):
        data = struct.pack("<HH", len(payload), len(payload)) + payload
        return struct.pack("<I", cab.checksum(data)) + data

    first = block(b"abcafter")
    second = block(xml)
    start = table + len(members)
    size = start + len(first) + len(second)
    flags = 4 if reserved else 0
    data = cab.HEADER.pack(b"MSCF", 0, size, 0, table, 0, 3, 1, 2, 3, flags, 18, 0)
    if reserved:
        data += struct.pack("<HBB5I", 20, len(extra), 0, 0x00100000, size, 0, 0, 0)
    data += cab.FOLDER.pack(start, 1, 0) + extra
    data += cab.FOLDER.pack(start + len(first), 1, 0) + extra
    return data + members + first + second


class CabinetReplacement(unittest.TestCase):
    def test_preserves_installer_and_shifts_only_affected_offsets(self):
        for reserved in (False, True):
            with self.subTest(reserved=reserved):
                original = cab.Cabinet(fixture(reserved))
                replacement = b"example" * 8000
                edited = cab.Cabinet(original.replace("PAYLOAD.001", replacement))
                original.verify_replacement(edited, "payload.001", replacement)
                self.assertEqual(original.inspect()["installer_xml"], edited.inspect()["installer_xml"])
                self.assertEqual(edited.members["after.002"].start, len(replacement))
                self.assertEqual(edited.folders[0].count, 2)
                self.assertEqual(edited.folders[1].blocks, original.folders[1].blocks)

    def test_rejects_bad_blocks_bounds_and_unsafe_names(self):
        data = fixture()
        with self.assertRaisesRegex(ValueError, "checksum"):
            cab.Cabinet(data[:-1] + b"!")
        with self.assertRaisesRegex(ValueError, "Authenti"):
            cab.Cabinet(data + b"unauthenticated trailing bytes")
        with self.assertRaisesRegex(ValueError, "safe flat"):
            cab.Cabinet(data.replace(b"payload.001", b"../load.001"))

    def test_detects_member_metadata_drift(self):
        original = cab.Cabinet(fixture())
        changed = bytearray(original.replace("payload.001", b"test"))
        date = original.members["after.002"].table_offset + 10
        struct.pack_into("<H", changed, date, 999)
        with self.assertRaisesRegex(ValueError, "metadata changed"):
            original.verify_replacement(cab.Cabinet(changed), "payload.001", b"test")


if __name__ == "__main__":
    unittest.main()
