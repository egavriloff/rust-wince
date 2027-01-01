#!/usr/bin/env bash
# Host crypto and OpenSSL interoperability coverage with production Mbed TLS config.
set -euo pipefail
export LC_ALL=C
source_dir=${1:-target/tls-sources}
root=$PWD
digest=bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b
archive=mbedtls-3.6.8.tar.bz2
(cd "$source_dir" && printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c -)
source_dir=$(cd "$source_dir" && pwd)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
tar -xf "$source_dir/$archive" -C "$scratch"
backend=$scratch/mbedtls-3.6.8
flags=(-shared -fPIC -O2)
case $(uname -s) in
    Darwin) ;;
    *) flags+=(-Wl,-z,defs) ;;
esac
"${CC:-cc}" "${flags[@]}" -I"$backend/include" -I"$root/native/wince-tls" -include "$root/native/wince-tls/platform.h" \
    -D'MBEDTLS_CONFIG_FILE="config.h"' \
    "$backend"/library/*.c native/wince-tls/{engine,heap}.c tests/tls/platform_host.c -o "$scratch/wince-tls.so"
bash tests/tls/make-fixtures.sh "$scratch/fixtures" > "$scratch/fixtures.log" 2>&1 || {
    cat "$scratch/fixtures.log" >&2
    exit 1
}
WINCE_TEST_LIB="$scratch/wince-tls.so" WINCE_TEST_FIXTURES="$scratch/fixtures" \
    python3 -B tests/tls/interop.py
