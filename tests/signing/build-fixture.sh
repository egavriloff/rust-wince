#!/bin/bash
# Run in the pinned CE SDK from the workspace root.
set -euo pipefail
cross=arm-wince-mingw32ce
build=target/wince/build/signing-fixture
output=target/wince/bin/signing-fixture.dll
mkdir -p "$build" "$(dirname "$output")"
"$cross-as" -march=armv5te -o "$build/fixture.obj" tests/signing/fixture.s
"$cross-ld" --shared --entry fixture_entry -o "$build/fixture.dll" \
    "$build/fixture.obj" tests/signing/fixture.def
"$cross-strip" --strip-all -o "$build/stripped.dll" "$build/fixture.dll"
cargo wince finalize "$build/stripped.dll" "$output" "$@"
"$cross-objdump" -p "$output" > "$build/headers.txt"
"$cross-objdump" -d "$build/fixture.dll" > "$build/instructions.txt"
grep -q 'pei-arm-wince-little' "$build/headers.txt"
grep -Eq '^Subsystem[[:space:]]+00000009' "$build/headers.txt"
grep -Eq '^AddressOfEntryPoint[[:space:]]+0*[1-9a-f]' "$build/headers.txt"
grep -Eq '^Entry 5 [0-9a-f]*[1-9a-f][0-9a-f]* [0-9a-f]*[1-9a-f][0-9a-f]* Base Relocation Directory' "$build/headers.txt"
grep -wq WinceSigningMarker "$build/headers.txt"
if grep -q 'DLL Name:' "$build/headers.txt"; then
    echo 'Unexpected DLL dependency in signing fixture' >&2
    exit 1
fi
