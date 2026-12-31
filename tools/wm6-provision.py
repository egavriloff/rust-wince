#!/usr/bin/env python3
"""Write WM6 CertificateStore requests and optional provisioning CABs."""
import argparse
import base64
import hashlib
from pathlib import Path
import subprocess
import tempfile
import xml.etree.ElementTree as ET

STORES = {
    "normal": "Unprivileged Execution Trust Authorities",
    "privileged": "Privileged Execution Trust Authorities",
    "spc": "SPC",
}


def encode(document):
    ET.indent(document)
    return ET.tostring(document, encoding="utf-8", xml_declaration=True)


def certificate_request(store, thumbprint, der=None, role=None):
    doc = ET.Element("wap-provisioningdoc")
    root = ET.SubElement(doc, "characteristic", type="CertificateStore")
    store = ET.SubElement(root, "characteristic", type=store)
    if der is None:
        ET.SubElement(store, "nocharacteristic", type=thumbprint)
    else:
        entry = ET.SubElement(store, "characteristic", type=thumbprint)
        ET.SubElement(entry, "parm", name="EncodedCertificate",
                      value=base64.b64encode(der).decode("ascii"))
        if role is not None:
            ET.SubElement(entry, "parm", name="Role", value=str(role))
    return encode(doc)


def query_request():
    doc = ET.Element("wap-provisioningdoc")
    root = ET.SubElement(doc, "characteristic", type="CertificateStore")
    for store in STORES.values():
        ET.SubElement(root, "characteristic-query", type=store)
    policy = ET.SubElement(doc, "characteristic", type="SecurityPolicy")
    for identifier in ("4097", "4101", "4102", "4119", "4122", "4123"):
        ET.SubElement(policy, "parm-query", name=identifier)
    return encode(doc)


def cabinet(xml):
    with tempfile.TemporaryDirectory(prefix="wm6-provision-") as scratch:
        directory = Path(scratch)
        (directory / "_setup.xml").write_bytes(xml)
        subprocess.run(["gcab", "-cz", "request.cab", "_setup.xml"],
                       cwd=directory, check=True)
        return (directory / "request.cab").read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("certificate_der", type=Path, help="public X.509 certificate in DER")
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--store", choices=STORES, default="normal")
    parser.add_argument("--role", type=int, help="decimal SPC role mask")
    parser.add_argument("--cab", action="store_true", help="also create unsigned MSZIP CABs")
    args = parser.parse_args()
    if args.role is not None and (args.store != "spc" or not 0 <= args.role <= 0xFFFFFFFF):
        parser.error("--role requires --store spc and a value between 0 and 4294967295")
    try:
        with args.certificate_der.open("rb") as stream:
            der = stream.read(1024 * 1024 + 1)
        if not der or der[0] != 0x30 or len(der) > 1024 * 1024:
            parser.error("supply the public X.509 certificate exported by cargo-wince in DER")
        # Confirm the complete input is a single X.509 certificate in DER.
        certificate = subprocess.run(
            ["openssl", "x509", "-inform", "DER", "-outform", "DER"],
            input=der, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False,
        )
        if certificate.returncode or certificate.stdout != der:
            parser.error("supply a single public X.509 certificate in DER")
        generate(args, der)
    except (OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


def generate(args, der):
    # CertificateStore addresses certificates by SHA-1 thumbprint.
    thumbprint = hashlib.sha1(der).hexdigest().upper()
    out = args.output_directory
    store = STORES[args.store]
    install = certificate_request(store, thumbprint, der, args.role)
    remove = certificate_request(store, thumbprint)
    outputs = {
        f"install-{args.store}.xml": install,
        f"remove-{args.store}.xml": remove,
        "query.xml": query_request(),
    }
    if args.cab:
        outputs[f"install-{args.store}.cab"] = cabinet(install)
        outputs[f"remove-{args.store}.cab"] = cabinet(remove)
    out.mkdir(exist_ok=True)
    for name in outputs:
        path = out / name
        if path.exists() or path.is_symlink():
            raise FileExistsError(f"output already exists: {path}")
    for name, data in outputs.items():
        with (out / name).open("xb") as stream:
            stream.write(data)


if __name__ == "__main__":
    main()
