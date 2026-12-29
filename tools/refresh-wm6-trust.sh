#!/usr/bin/env bash
# Run from the project root so cargo-wince reads the project .env.
set -euo pipefail
export LC_ALL=C

bundle=${1:-target/wm6-trust}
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

cargo run --offline --locked -p cargo-wince -- cert-manager-shortcuts "$bundle"
cp docs/certificate-manager.md "$bundle/DEVICE-TEST.md"

(
    cd -- "$bundle"
    manifest=$(mktemp .SHA256SUMS.XXXXXXXX)
    trap 'rm -f -- "$manifest"' EXIT
    shasum -a 256 -- "${public_files[@]}" ./*.lnk DEVICE-TEST.md > "$manifest"
    chmod 644 "$manifest"
    mv -f -- "$manifest" SHA256SUMS
)
