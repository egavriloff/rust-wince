#!/usr/bin/env bash
# Obtain the official release archive. The CE build itself runs offline.
set -euo pipefail
out=${1:-target/tls-sources}
name=mbedtls-3.6.8
archive=$name.tar.bz2
digest=bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b
mkdir -p "$out"
if [[ ! -f $out/$archive ]]; then
    tmp=$(mktemp "$out/.mbedtls.XXXXXXXX")
    trap 'rm -f -- "$tmp"' EXIT
    curl -fsSL --retry 2 -o "$tmp" "https://github.com/Mbed-TLS/mbedtls/releases/download/$name/$archive"
    printf '%s  %s\n' "$digest" "$tmp" | shasum -a 256 -c -
    mv "$tmp" "$out/$archive"
fi
(cd "$out" && printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c -)
