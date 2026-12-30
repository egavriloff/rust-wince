#!/usr/bin/env bash
# Run from the project root with a fresh tests/sdk.sh check-ce output directory.
set -euo pipefail
export LC_ALL=C

if [[ $# != 2 ]]; then
    echo "Usage: $0 <isolated SDK check-ce output> <new bundle directory>" >&2
    exit 2
fi
build=$1
bundle=${2%/}
archive=$bundle.zip
if [[ -e "$bundle" || -L "$bundle" || -e "$archive" || -L "$archive" ||
    -e "$archive.sha256" || -L "$archive.sha256" ]]; then
    echo 'Choose a new bundle directory and ZIP path' >&2
    exit 2
fi

cargo build --offline --locked -p cargo-wince
cli=$PWD/target/debug/cargo-wince
profile=legacy-ce-sha1
identity=wince-development
ca=wince-development-ca
stage=$(mktemp -d "$(dirname -- "$bundle")/.execution-trust.XXXXXXXX")
stage=$(cd -- "$stage" && pwd -P)
trap 'rm -rf -- "$stage"' EXIT
package=$stage/bundle
device=$package/ExecutionTrust
desktop=$package/desktop
mkdir -p "$device" "$desktop" "$stage/cab"
cp "$build/bin/signing-wince.exe" "$device/trust-unsigned.exe"
cp "$build/bin/signing-fixture.dll" "$device/trust-unsigned.dll"
(
    cd -- "$build"
    awk '$2 == "target/wince/bin/signing-wince.exe" || $2 == "target/wince/bin/signing-fixture.dll" {
        sub("target/wince/", "", $2)
        printf "%s  %s\n", $1, $2
    }' inspection/manifest.txt > "$stage/sdk-sha256"
    [[ $(wc -l < "$stage/sdk-sha256") -eq 2 ]]
    shasum -a 256 -c "$stage/sdk-sha256"
)
cp "$build/inspection/manifest.txt" "$desktop/SDK-BUILD.txt"
cp docs/execution-trust.md "$package/DEVICE-TEST.md"

"$cli" cert export "$ca" "$desktop/$ca.pem"
"$cli" cert export "$ca" "$desktop/$ca.der" --format der
"$cli" cert export "$identity" "$desktop/$identity.der" --format der
cp "$desktop/$ca.der" "$desktop/$identity.der" "$device/"
"$cli" execution-trust-shortcuts "$device"

# Identical installer metadata and unsigned application in both containers.
# Windows Mobile uses the _setup.xml file to install and track the payload.
cp tools/execution-trust-cab.xml "$stage/cab/_setup.xml"
cp "$device/trust-unsigned.exe" "$stage/cab/trustcab.001"
(
    cd -- "$stage/cab"
    gcab -c ../trust-unsigned.cab _setup.xml trustcab.001
)
mv -- "$stage/trust-unsigned.cab" "$device/trust-unsigned.cab"

for extension in exe dll cab; do
    unsigned=$device/trust-unsigned.$extension
    signed=$device/trust-signed.$extension
    "$cli" sign "$unsigned" "$signed" --identity "$identity" --profile "$profile"
    printf '\n%s\n' "$(basename -- "$unsigned")"
    if result=$("$cli" verify "$unsigned" --profile "$profile" 2>&1) ||
        ! grep -Fxq 'signature=unsigned' <<< "$result"; then
        printf '%s\n' "$result" >&2
        exit 1
    fi
    printf '%s\n' "$result"
    printf '\n%s\n' "$(basename -- "$signed")"
    "$cli" verify "$signed" --profile "$profile" --trust "$desktop/$ca.pem"

    # Check the embedded signer against the public DER used for device observations.
    osslsigncode extract-signature -in "$signed" -out "$stage/signature.der" >/dev/null
    openssl smime -verify -noverify -inform DER -in "$stage/signature.der" \
        -signer "$stage/signer.pem" -out /dev/null
    openssl x509 -in "$stage/signer.pem" -outform DER |
        cmp - "$desktop/$identity.der"
    rm -- "$stage/signature.der" "$stage/signer.pem"
done

# The supervisor has its own filename so a lost worker command cannot recurse.
cp "$device/trust-signed.exe" "$device/trust-runner.exe"

for variant in unsigned signed; do
    mkdir "$stage/$variant"
    gcab -x -C "$stage/$variant" "$device/trust-$variant.cab"
    cmp "$stage/$variant/_setup.xml" tools/execution-trust-cab.xml
    cmp "$stage/$variant/trustcab.001" "$device/trust-unsigned.exe"
done

(
    cd -- "$package"
    shasum -a 256 DEVICE-TEST.md ExecutionTrust/* desktop/* > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
    zip -q -X "$stage/public.zip" DEVICE-TEST.md SHA256SUMS ExecutionTrust/* desktop/*
)
unzip -tq "$stage/public.zip"
mv -- "$package" "$bundle"
mv -- "$stage/public.zip" "$archive"
(
    cd -- "$(dirname -- "$archive")"
    name=$(basename -- "$archive")
    shasum -a 256 -- "$name" | tee "$name.sha256"
)
