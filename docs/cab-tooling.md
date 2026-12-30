# Inspect and replace Windows CE CAB payloads

`tools/wince-cab.py` handles flat, single-volume, uncompressed MSCF 1.3
archives. It validates member ranges, folder boundaries and any supplied
CFDATA checksum. Its JSON inspection includes CFFILE attributes, DOS dates
and times, member digests, folder reserves and the installer XML tree.
Legacy `.000` control data and `.999` setup code remain raw archive
members. Use a legacy metadata decoder when inspecting `.000` records.
[Microsoft CAB format](https://download.microsoft.com/download/4/d/a/4da14f27-b4ef-4170-a6e6-5b1ef85b1baa/%5Bms-cab%5D.pdf).

```sh
python3 tools/wince-cab.py inspect original.cab
python3 tools/wince-cab.py extract original.cab target/extracted
python3 tools/wince-cab.py replace original.cab ARCHIVE.001 signed.dll target/rebuilt.cab
python3 tools/wince-cab.py verify-replacement original.cab ARCHIVE.001 signed.dll target/rebuilt-signed.cab
```

Replacement changes one member. The tool preserves entry order, timestamps,
attributes, folder membership, application reserves, untouched folder blocks
and all other payload bytes. It recomputes offsets and the affected
folder's data blocks. The rebuilt CAB is unsigned. Sign it as a new artifact
and run the replacement check again against the signed output. Compare the
DLL section bytes before and after signing separately. Keep every input and
output on the host until the intended ROM and rollback path are established.

## Cabinets with Authenticode folder reserves

Stock osslsigncode 2.17 interprets the 16-bit cabinet reserve length and two
adjacent byte-sized reserve fields as one 32-bit length. It also strides
through signed folder records as if the folder reserves were empty.
`tools/osslsigncode-2.17-cab-reserve.patch` adapts these paths to the
separate CAB fields and keeps the existing Authenticode signing backend.
It also accepts a reserved CAB body with an empty signature and a declared
signature position at the end of the body. Signature removal that would
discard application reserves returns an error. [osslsigncode CAB backend](https://github.com/mtrojnar/osslsigncode/blob/2.17/cab.c).

Build a local copy of osslsigncode 2.17 from the upstream source archive
with SHA-256 `f7cac329d3bf1330ddc47f4ecea1ba5179757b5cf86663f4d27cd0d9253c1fcf`.
Apply the patch from the source directory and keep the system backend in
place. The commands below assume a supported OpenSSL and zlib are visible
to CMake. Pass `-DOPENSSL_ROOT_DIR` if needed.

```sh
patch -d /absolute/path/to/osslsigncode-2.17 -p1 < tools/osslsigncode-2.17-cab-reserve.patch
cmake -S /absolute/path/to/osslsigncode-2.17 -B /absolute/path/to/backend-build
cmake --build /absolute/path/to/backend-build
export PATH="/absolute/path/to/backend-build:$PATH"

cargo wince sign target/rebuilt.cab target/rebuilt-signed.cab --profile legacy-ce-sha1
cargo wince verify target/rebuilt-signed.cab --profile legacy-ce-sha1 --trust release-ca.pem
```

Both commands use the configured signing infrastructure. The host can
verify the integrity of the new CAB and its development chain independently
of CE installer policy. Validate install, setup callbacks, reboot and
uninstall on the intended ROM.
