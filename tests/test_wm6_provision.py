import base64
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET


class Wm6Provisioning(unittest.TestCase):
    def test_only_exact_normal_entry_can_change(self):
        tool = Path(__file__).resolve().parents[1] / "tools" / "wm6-provision.py"
        with tempfile.TemporaryDirectory() as scratch:
            directory = Path(scratch)
            leaf = directory / "leaf.der"
            der = bytes.fromhex("3003020101")
            leaf.write_bytes(der)
            subprocess.run([sys.executable, tool, leaf, directory], check=True)

            thumbprint = hashlib.sha1(der).hexdigest().upper()
            for filename, tag in [
                ("install-normal.xml", "characteristic"),
                ("remove-normal.xml", "nocharacteristic"),
            ]:
                doc = ET.parse(directory / filename).getroot()
                self.assertEqual(doc.tag, "wap-provisioningdoc")
                [csp] = doc
                self.assertEqual(csp.attrib, {"type": "CertificateStore"})
                [store] = csp
                self.assertEqual(store.attrib, {"type": "Unprivileged Execution Trust Authorities"})
                [node] = store
                self.assertEqual(node.tag, tag)
                self.assertEqual(node.attrib, {"type": thumbprint})
                if tag == "characteristic":
                    [encoded] = node
                    self.assertEqual(encoded.tag, "parm")
                    self.assertEqual(encoded.get("name"), "EncodedCertificate")
                    self.assertEqual(base64.b64decode(encoded.get("value"), validate=True), der)
                else:
                    self.assertEqual(len(node), 0)

            query = ET.parse(directory / "query.xml").getroot()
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
                [("parm-query", identifier) for identifier in ("4097", "4101", "4102", "4122", "4123")],
            )
