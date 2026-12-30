#!/usr/bin/env python3
"""Write WM6 trust requests for an already-authorized management channel."""
import argparse
import base64
import hashlib
from pathlib import Path
import xml.etree.ElementTree as ET

NORMAL = "Unprivileged Execution Trust Authorities"


def write(out, filename, document):
    ET.indent(document)
    with (out / filename).open("xb") as stream:
        ET.ElementTree(document).write(stream, encoding="utf-8", xml_declaration=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("leaf_der", type=Path)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    der = args.leaf_der.read_bytes()
    if not der or der[0] != 0x30 or len(der) > 1024 * 1024:
        parser.error("supply the public X.509 leaf exported by cargo-wince in DER")
    # CertificateStore addresses certificates by SHA-1 thumbprint.
    thumbprint = hashlib.sha1(der).hexdigest().upper()
    out = args.output_directory
    out.mkdir(exist_ok=True)
    for install in (True, False):
        doc = ET.Element("wap-provisioningdoc")
        root = ET.SubElement(doc, "characteristic", type="CertificateStore")
        store = ET.SubElement(root, "characteristic", type=NORMAL)
        if install:
            entry = ET.SubElement(store, "characteristic", type=thumbprint)
            ET.SubElement(entry, "parm", name="EncodedCertificate",
                          value=base64.b64encode(der).decode("ascii"))
        else:
            ET.SubElement(store, "nocharacteristic", type=thumbprint)
        write(out, "install-normal.xml" if install else "remove-normal.xml", doc)

    doc = ET.Element("wap-provisioningdoc")
    root = ET.SubElement(doc, "characteristic", type="CertificateStore")
    for store in (NORMAL, "Privileged Execution Trust Authorities", "SPC"):
        ET.SubElement(root, "characteristic-query", type=store)
    policy = ET.SubElement(doc, "characteristic", type="SecurityPolicy")
    for identifier in ("4097", "4101", "4102", "4122", "4123"):
        ET.SubElement(policy, "parm-query", name=identifier)
    write(out, "query.xml", doc)


if __name__ == "__main__":
    main()
