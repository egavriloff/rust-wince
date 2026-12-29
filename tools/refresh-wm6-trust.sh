#!/usr/bin/env bash
# Run from the project root so cargo-wince reads the project .env.
set -euo pipefail
export LC_ALL=C

bundle=${1:-target/wm6-trust}
archive=${2:-${bundle%/}-public.zip}
public_files=(
    cert-manager-signed.exe disposable-test.der
    wince-development-ca.der wince-development-ca.pem
    wince-development.der wince-development.pem
    install-normal.xml query.xml remove-normal.xml
)

for file in "${public_files[@]}"; do
    if [[ ! -f "$bundle/$file" ]]; then
        printf 'Missing public bundle file: %s\n' "$bundle/$file" >&2
        exit 1
    fi
done

shortcut_names=$(cargo run --offline --locked -p cargo-wince -- cert-manager-shortcuts "$bundle")
while IFS= read -r name; do
    public_files+=("$name")
done <<< "$shortcut_names"
public_files+=(DEVICE-TEST.md)

cp docs/certificate-manager.md "$bundle/DEVICE-TEST.md"

(
    cd -- "$bundle"
    manifest=$(mktemp .SHA256SUMS.XXXXXXXX)
    trap 'rm -f -- "$manifest"' EXIT
    shasum -a 256 -- "${public_files[@]}" > "$manifest"
    chmod 644 "$manifest"
    mv -f -- "$manifest" SHA256SUMS
)

archive_parent=$(cd -- "$(dirname -- "$archive")" && pwd -P)
staging=$(mktemp -d "$archive_parent/.wm6-public.XXXXXXXX")
trap 'rm -rf -- "$staging"' EXIT
(
    cd -- "$bundle"
    zip -q -X "$staging/public.zip" "${public_files[@]}" SHA256SUMS
)
mv -f -- "$staging/public.zip" "$archive"
