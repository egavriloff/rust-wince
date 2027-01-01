#!/usr/bin/env bash
# Run from the workspace root. Results are unsigned build inputs.
set -euo pipefail
if [[ $# != 1 || -e $1 || -L $1 ]]; then
    echo "Usage: $0 <new unsigned build directory>" >&2
    exit 2
fi
sources=${WINCE_TLS_SOURCES:-"$PWD/target/tls-sources"}
image=${WINCE_SDK_IMAGE:-rust-wince-sdk:dev}
test -f "$sources/mbedtls-3.6.8.tar.bz2"
image_id=$(docker image inspect --format '{{.Id}}' "$image")
mkdir "$1"
out=$(cd "$1" && pwd)
revision=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain) ]]; then revision+=-dirty; fi
bzip2 -dc "$sources/mbedtls-3.6.8.tar.bz2" | docker run --rm --network none -i \
    -v "$PWD:/source:ro" -v "$sources:/vendor:ro" -v "$out:/out" \
    -e WINCE_REVISION="$revision" -e WINCE_IMAGE="$image_id" "$image_id" bash /source/tools/build-tls-sdk.sh
