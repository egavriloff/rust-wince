#!/usr/bin/env bash
# Run from the workspace root on the signing host.
set -euo pipefail
export LC_ALL=C
if [[ $# != 2 || -e $2 || -L $2 ]]; then
    echo "Usage: $0 <isolated unsigned TLS build> <new deploy directory>" >&2
    exit 2
fi
build=$1
bundle=${2%/}
if [[ -z ${WINCE_SIGN_PASSWORD_FILE:-} || ! -f $WINCE_SIGN_PASSWORD_FILE || ! -r $WINCE_SIGN_PASSWORD_FILE ]]; then
    echo 'Set WINCE_SIGN_PASSWORD_FILE to the readable password file for wince-development.' >&2
    exit 1
fi

cargo build --offline --locked -p cargo-wince
export PATH="$PWD/target/debug:$PATH"
identity=wince-development
profile=legacy-ce-sha1
stage=$(mktemp -d "$(dirname -- "$bundle")/.wince-tls.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
package=$stage/WinCETls
mkdir "$package"
names=(wince-tls.dll wince-tls-test.exe)
for name in "${names[@]}"; do
    cp "$build/bin/$name" "$stage/$name"
    awk -v file="bin/$name" -v name="$name" '
        $2 == file && length($1) == 64 && $1 ~ /^[a-f0-9]+$/ { print $1 "  " name; n++ }
        END { exit !(n == 1) }' "$build/inspection/manifest.txt" > "$stage/input.sha256"
    (cd "$stage" && shasum -a 256 -c input.sha256)
    cargo wince finalize "$stage/$name" "$package/$name" --signed \
        --sign-with "$identity" --sign-profile "$profile"
    cargo wince verify "$package/$name" --identity "$identity" --profile "$profile"
done

cp "$build/Mbed-TLS-LICENSE" "$package/"
cp "$build/inspection/manifest.txt" "$package/BUILD.txt"
cp examples/wince-tls-test/DEVICE-TEST.txt "$package/"
cp native/wince-tls/wince_tls.h "$package/"
(
    cd "$package"
    shasum -a 256 "${names[@]}" DEVICE-TEST.txt Mbed-TLS-LICENSE BUILD.txt wince_tls.h > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
)
mv -- "$package" "$bundle"
