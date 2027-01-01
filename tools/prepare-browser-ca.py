"""Select roots accepted by the WinCE DLL's production CA loader."""
from ctypes import byref
import hashlib
from pathlib import Path
import re
import sys

from interop import API, Error, Memory, P


def main():
    source = Path(sys.argv[1]).read_bytes()
    if len(source) > 1024 * 1024:
        raise ValueError("CA source exceeds the DLL buffer limit")
    begin = b"-----BEGIN CERTIFICATE-----"
    end = b"-----END CERTIFICATE-----"
    certs = re.findall(re.escape(begin) + rb"\r?\n[A-Za-z0-9+/=\r\n]+" + re.escape(end), source)
    if not certs or len(certs) != source.count(begin) or len(certs) != source.count(end):
        raise ValueError("incomplete or malformed PEM blocks")
    error = Error()

    def load(data):
        context = P()
        if API.create(1, 0, byref(context), byref(error)):
            raise RuntimeError(error.describe())
        try:
            status = API.ca(context, data, len(data), byref(error))
            return status, error.describe()
        finally:
            API.destroy(context)

    if API.initialize(byref(error)):
        raise RuntimeError(error.describe())
    try:
        selected = []
        for number, cert in enumerate(certs, 1):
            status, details = load(cert)
            if status == 0:
                selected.append(cert.replace(b"\r\n", b"\n") + b"\n")
            elif status == -5:
                print(f"Skipped root {number} sha256={hashlib.sha256(cert).hexdigest()} "
                      f"backend={details[0]} {details[3]}", file=sys.stderr)
            else:
                raise RuntimeError(details)
        if not selected:
            raise ValueError("no compatible roots")
        result = b"".join(selected)
        status, details = load(result)
        if status:
            raise RuntimeError(f"compatible bundle rejected: {details}")
        memory = Memory()
        if API.memory(byref(memory), byref(error)) or memory.live:
            raise RuntimeError(f"TLS backend memory remains allocated: {memory.live} bytes")
    finally:
        if API.shutdown(byref(error)):
            raise RuntimeError(error.describe())
    with Path(sys.argv[2]).open("xb") as file:
        file.write(result)
    print(f"Root source SHA-256 {hashlib.sha256(source).hexdigest()}", file=sys.stderr)
    print(f"Accepted {len(selected)}/{len(certs)} roots; SHA-256 {hashlib.sha256(result).hexdigest()}",
          file=sys.stderr)


if __name__ == "__main__":
    main()
