import base64
import hashlib
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET


TESTS = Path(__file__).resolve().parent
TOOL = TESTS.parent / "tools" / "wm6-provision.py"
FIXTURE = TESTS / "signing" / "certificate-manager-fixture.pem"


class Wm6Provisioning(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.directory = Path(scratch.name)
        self.leaf = self.directory / "leaf.der"
        self.der = subprocess.check_output(["openssl", "x509", "-in", FIXTURE, "-outform", "DER"])
        self.leaf.write_bytes(self.der)
        self.thumbprint = hashlib.sha1(self.der).hexdigest().upper()

    def generate(self, *args, check=True):
        return subprocess.run(
            [sys.executable, TOOL, self.leaf, self.directory, *args],
            capture_output=True, check=check,
        )

    def assert_requests(self, name, store_name, role=None):
        for operation, tag in [
            ("install", "characteristic"),
            ("remove", "nocharacteristic"),
        ]:
            doc = ET.parse(self.directory / f"{operation}-{name}.xml").getroot()
            self.assertEqual(doc.tag, "wap-provisioningdoc")
            [csp] = doc
            self.assertEqual(csp.attrib, {"type": "CertificateStore"})
            [store] = csp
            self.assertEqual(store.attrib, {"type": store_name})
            [node] = store
            self.assertEqual(node.tag, tag)
            self.assertEqual(node.attrib, {"type": self.thumbprint})
            if operation == "install":
                expected = [("EncodedCertificate", base64.b64encode(self.der).decode("ascii"))]
                if role is not None:
                    expected.append(("Role", str(role)))
                self.assertEqual([param.tag for param in node], ["parm"] * len(expected))
                self.assertEqual([param.attrib for param in node],
                                 [{"name": key, "value": value} for key, value in expected])
            else:
                self.assertEqual(len(node), 0)

    def test_only_exact_normal_entry_can_change(self):
        self.generate()
        self.assert_requests("normal", "Unprivileged Execution Trust Authorities")

        query = ET.parse(self.directory / "query.xml").getroot()
        certificate_store, security_policy = query
        self.assertEqual(certificate_store.get("type"), "CertificateStore")
        self.assertEqual(security_policy.get("type"), "SecurityPolicy")
        self.assertEqual(
            [(node.tag, node.get("type")) for node in certificate_store],
            [("characteristic-query", name) for name in (
                "Unprivileged Execution Trust Authorities",
                "Privileged Execution Trust Authorities",
                "SPC",
            )],
        )
        self.assertEqual(
            [(node.tag, node.get("name")) for node in security_policy],
            [("parm-query", identifier)
             for identifier in ("4097", "4101", "4102", "4119", "4122", "4123")],
        )

    def test_spc_role_only_on_install(self):
        self.generate("--store", "spc", "--role", "16")
        self.assert_requests("spc", "SPC", role=16)

    def test_rejects_out_of_scope_role_and_malformed_der(self):
        for args in (
            ("--store", "privileged", "--role", "8"),
            ("--store", "spc", "--role", "-1"),
            ("--store", "spc", "--role", "4294967296"),
        ):
            with self.subTest(args=args):
                self.assertNotEqual(self.generate(*args, check=False).returncode, 0)
        for der in (b"\x30\x03\x02\x01\x01", self.der + b"\x00"):
            with self.subTest(length=len(der)):
                self.leaf.write_bytes(der)
                self.assertNotEqual(self.generate(check=False).returncode, 0)
        self.assertEqual(list(self.directory.iterdir()), [self.leaf])

    def test_preserves_existing_output(self):
        existing = self.directory / "remove-privileged.xml"
        existing.write_bytes(b"existing")
        self.assertNotEqual(self.generate("--store", "privileged", check=False).returncode, 0)
        self.assertEqual(existing.read_bytes(), b"existing")
        self.assertCountEqual(self.directory.iterdir(), [existing, self.leaf])

    @unittest.skipUnless(shutil.which("gcab"), "gcab is required for CAB round-trip")
    def test_privileged_cabs_match_sdk_container_and_exact_requests(self):
        self.generate("--store", "privileged", "--cab")
        self.assert_requests("privileged", "Privileged Execution Trust Authorities")
        for operation in ("install", "remove"):
            with self.subTest(operation=operation):
                stem = f"{operation}-privileged"
                cab = self.directory / f"{stem}.cab"
                data = cab.read_bytes()
                self.assertEqual(data[:4], b"MSCF")
                self.assertEqual(struct.unpack_from("<I", data, 8), (len(data),))
                # One folder, one file, neither cabinet reserves nor continuation.
                self.assertEqual(struct.unpack_from("<HHH", data, 26), (1, 1, 0))
                self.assertEqual(struct.unpack_from("<H", data, 42), (1,))  # MSZIP.
                extracted = self.directory / operation
                extracted.mkdir()
                subprocess.run(["gcab", "-x", "-C", extracted, cab], check=True)
                [setup] = extracted.iterdir()
                self.assertEqual(setup.name, "_setup.xml")
                self.assertEqual(setup.read_bytes(), (self.directory / f"{stem}.xml").read_bytes())
