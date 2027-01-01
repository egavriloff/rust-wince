#!/usr/bin/env bash
# Collect separate verified build inputs. These PEs are unsigned.
set -euo pipefail
export LC_ALL=C
if [[ $# != 4 || -e $4 || -L $4 ]]; then
    echo "Usage: $0 <make check-ce output> <isolated TLS build> <CA PEM> <new input directory>" >&2
    exit 2
fi
browser=$1
tls=$2
ca=$3
out=${4%/}
stage=$(mktemp -d "$(dirname -- "$out")/.browser-input.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/bin" "$stage/licenses/mbedtls"
browser_manifest=$browser/inspection/manifest.txt
tls_manifest=$tls/inspection/manifest.txt
for name in wince-browser.exe wince-tls.dll; do
    case $name in
        wince-browser.exe) root=$browser; manifest=$browser_manifest ;;
        wince-tls.dll) root=$tls; manifest=$tls_manifest ;;
    esac
    cp "$root/bin/$name" "$stage/bin/$name"
    awk -v name="$name" '
        $2 ~ ("(^|/)bin/" name "$") && length($1) == 64 && $1 ~ /^[a-f0-9]+$/ { print $1 "  bin/" name; n++ }
        END { exit !(n == 1) }' "$manifest" >> "$stage/PE-SHA256SUMS"
done
(cd "$stage" && shasum -a 256 -c PE-SHA256SUMS)
grep -q '^-----BEGIN CERTIFICATE-----$' "$ca"
test "$(wc -c < "$ca")" -le 1048576
cp "$ca" "$stage/ca-bundle.pem"
cp examples/wince-browser/fixtures/home.html "$stage/home.html"
cp examples/wince-browser/DEVICE-TEST.txt "$stage/"
cp "$tls/Mbed-TLS-LICENSE" "$stage/licenses/mbedtls/"
for name in adler2 miniz_oxide zune-jpeg zune-core; do
    mkdir "$stage/licenses/$name"
    cp crates/wince-web/vendor/"$name"/LICENSE* "$stage/licenses/$name/"
done
(
    cd "$stage"
    shasum -a 256 ca-bundle.pem home.html licenses/*/* > ASSET-SHA256SUMS
)
repo_commit=$(git rev-parse HEAD)
{
    printf 'UNSIGNED BUILD INPUTS\nsource=%s\n\nBrowser manifest\n' "$repo_commit"
    cat "$browser_manifest"
    printf '\nTLS manifest\n'
    cat "$tls_manifest"
    printf '\nCA bundle\n'
    (cd "$stage" && shasum -a 256 ca-bundle.pem)
} > "$stage/BUILD.txt"
mv -- "$stage" "$out"
