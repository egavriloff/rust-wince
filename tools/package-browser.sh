#!/usr/bin/env bash
# Run from the workspace root on the signing host.
set -euo pipefail
export LC_ALL=C

if [[ $# != 2 || -e $2 || -L $2 ]]; then
    echo "Usage: $0 <browser build inputs> <new deploy directory>" >&2
    exit 2
fi
inputs=$1
bundle=${2%/}
if [[ -z ${WINCE_SIGN_PASSWORD_FILE:-} || ! -f $WINCE_SIGN_PASSWORD_FILE || ! -r $WINCE_SIGN_PASSWORD_FILE ]]; then
    echo 'Set WINCE_SIGN_PASSWORD_FILE to the readable password file for wince-development.' >&2
    exit 1
fi

cargo build --offline --locked -p cargo-wince
export PATH="$PWD/target/debug:$PATH"
identity=wince-development
profile=legacy-ce-sha1
stage=$(mktemp -d "$(dirname -- "$bundle")/.wince-browser.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
package=$stage/WinCEBrowser
mkdir "$package"
names=(wince-browser.exe wince-tls.dll)
for name in "${names[@]}"; do
    cp "$inputs/bin/$name" "$stage/$name"
    awk -v file="bin/$name" -v name="$name" '
        $2 == file && length($1) == 64 && $1 ~ /^[a-f0-9]+$/ { print $1 "  " name; n++ }
        END { exit !(n == 1) }' "$inputs/PE-SHA256SUMS" > "$stage/input.sha256"
    (cd "$stage" && shasum -a 256 -c input.sha256)
    cargo wince finalize "$stage/$name" "$package/$name" --signed \
        --sign-with "$identity" --sign-profile "$profile"
    cargo wince verify "$package/$name" --identity "$identity" --profile "$profile"
done

contents=(home.html ca-bundle.pem DEVICE-TEST.txt BUILD.txt)
for name in "${contents[@]}"; do cp "$inputs/$name" "$package/"; done
cp -R "$inputs/licenses" "$package/"
grep -q '^-----BEGIN CERTIFICATE-----$' "$package/ca-bundle.pem"
(
    cd "$package"
    shasum -a 256 "${names[@]}" "${contents[@]}" licenses/*/* > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
)
mv -- "$package" "$bundle"
