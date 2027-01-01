#!/usr/bin/env bash
# Run from the workspace root on the signing host.
set -euo pipefail
export LC_ALL=C

if [[ $# != 2 ]]; then
    echo "Usage: $0 <isolated SDK check-ce output> <new deploy directory>" >&2
    exit 2
fi
build=$1
bundle=${2%/}
if [[ -e "$bundle" || -L "$bundle" ]]; then
    echo 'Choose a new deploy directory.' >&2
    exit 2
fi
if [[ -z ${WINCE_SIGN_PASSWORD_FILE:-} || ! -f $WINCE_SIGN_PASSWORD_FILE || ! -r $WINCE_SIGN_PASSWORD_FILE ]]; then
    echo 'Set WINCE_SIGN_PASSWORD_FILE to the readable password file for wince-development.' >&2
    exit 1
fi

cargo build --offline --locked -p cargo-wince
export PATH="$PWD/target/debug:$PATH"
identity=wince-development
profile=legacy-ce-sha1
exe=dll-smoke-wince.exe
dll=rust-smoke-wince.dll
stage=$(mktemp -d "$(dirname -- "$bundle")/.dll-smoke.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
package=$stage/RustDllSmoke
mkdir "$package"

# Check the exact input pair from the isolated build before signing.
awk -v exe="$exe" -v dll="$dll" '
    $2 == "target/wince/bin/" exe || $2 == "target/wince/bin/" dll {
        sub("target/wince/", "", $2)
        print $1 "  " $2
    }' "$build/inspection/manifest.txt" > "$stage/unsigned.sha256"
[[ $(wc -l < "$stage/unsigned.sha256") -eq 2 ]]
for name in "$exe" "$dll"; do
    suffix="bin/$name"
    awk -v path="$suffix" '$2 == path { found++ } END { exit !(found == 1) }' "$stage/unsigned.sha256"
done
cp "$build/bin/$exe" "$build/bin/$dll" "$stage/"
(
    cd -- "$stage"
    sed 's@  bin/@  @' unsigned.sha256 | shasum -a 256 -c -
)

for name in "$exe" "$dll"; do
    cargo wince finalize "$stage/$name" "$package/$name" --signed \
        --sign-with "$identity" --sign-profile "$profile"
    cargo wince verify "$package/$name" --identity "$identity" --profile "$profile"
done

cp examples/dll-smoke/DEVICE-TEST.txt "$package/"
(
    cd -- "$package"
    shasum -a 256 "$exe" "$dll" DEVICE-TEST.txt > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
)
mv -- "$package" "$bundle"
