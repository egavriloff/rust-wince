#!/usr/bin/env bash
# Filter a trusted PEM root source to the exact Mbed TLS profile supported by the DLL.
set -euo pipefail
export LC_ALL=C
if [[ $# != 2 || -e $2 || -L $2 ]]; then
    echo "Usage: $0 <trusted CA source PEM> <new compatible CA PEM>" >&2
    exit 2
fi
root=$PWD
source_dir=${WINCE_TLS_SOURCE_DIR:-target/tls-sources}
source_dir=$(cd "$source_dir" && pwd)
archive=mbedtls-3.6.8.tar.bz2
digest=bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b
(cd "$source_dir" && printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c - >&2)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
tar -xf "$source_dir/$archive" -C "$scratch"
backend=$scratch/mbedtls-3.6.8
flags=(-shared -fPIC -O2)
case $(uname -s) in
    Darwin) ;;
    *) flags+=(-Wl,-z,defs) ;;
esac
"${CC:-cc}" "${flags[@]}" -I"$backend/include" -I"$root/native/wince-tls" \
    -include "$root/native/wince-tls/platform.h" -D'MBEDTLS_CONFIG_FILE="config.h"' \
    "$backend"/library/*.c native/wince-tls/{engine,heap}.c tests/tls/platform_host.c \
    -o "$scratch/wince-tls.so"
WINCE_TEST_LIB="$scratch/wince-tls.so" WINCE_TEST_FIXTURES="$scratch" \
    PYTHONPATH="$root/tests/tls" python3 -B tools/prepare-browser-ca.py "$1" "$2"
