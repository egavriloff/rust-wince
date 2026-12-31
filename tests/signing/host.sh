#!/bin/bash
# Real-tool regression tests. Pass a fresh diagnostic EXE and fixture DLL.
set -euo pipefail
cli=${1:?cargo-wince binary required}
exe=${2:?ARM diagnostic executable required}
dll=${3:?ARM test DLL required}
# Resolve fixtures before entering a project without the caller's .env.
cli="$(cd "$(dirname "$cli")" && pwd)/$(basename "$cli")"
exe="$(cd "$(dirname "$exe")" && pwd)/$(basename "$exe")"
dll="$(cd "$(dirname "$dll")" && pwd)/$(basename "$dll")"
unset WINCE_SIGNING_HOME WINCE_SIGNING_IDENTITY WINCE_SIGNING_PROFILE WINCE_BUILD_SIGNING
for tool in openssl osslsigncode gcab python3; do command -v "$tool" >/dev/null; done
openssl version
osslsigncode --version
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cd "$scratch"
export WINCE_SIGN_KEYSTORE="$scratch/keys"
export WINCE_SIGN_PASSWORD_FILE="$scratch/leaf.pass"
export WINCE_SIGN_ISSUER_PASSWORD_FILE="$scratch/issuer.pass"
mkdir -m 700 "$WINCE_SIGN_KEYSTORE"
(umask 077; openssl rand -hex 32 > "$WINCE_SIGN_PASSWORD_FILE"; openssl rand -hex 32 > "$WINCE_SIGN_ISSUER_PASSWORD_FILE")
printf 'cab fixture payload\n' > "$scratch/fixture.txt"
(cd "$scratch"; gcab -c package.cab fixture.txt)

cases=0
expect() {
    local expected=$1 text=$2 status=0 result
    shift 2
    result=$("$cli" "$@" 2>&1) || status=$?
    if [[ $status != "$expected" || $result != *"$text"* ]]; then
        printf 'Unexpected result (%s) for %s\n%s\n' "$status" "$*" "$result" >&2
        exit 1
    fi
    cases=$((cases + 1))
}

WINCE_SIGN_PASSWORD_FILE="$WINCE_SIGN_ISSUER_PASSWORD_FILE" expect 0 '' cert generate issuer --ca
expect 0 '' cert generate signer --issuer issuer
expect 0 '' cert generate unrelated --ca
expect 0 '' cert generate legacy --profile legacy-ce-sha1
expect 0 '' cert export signer "$scratch/signer.der" --format der
expect 0 'Code Signing' cert inspect "$scratch/signer.der" --format der
expect 0 '' cert import imported "$scratch/signer.der" --format der
expect 0 '' cert export imported "$scratch/imported.der" --format der
cmp "$scratch/signer.der" "$scratch/imported.der"
expect 0 '' cert export issuer "$scratch/issuer.pem"
expect 0 '' cert export unrelated "$scratch/unrelated.pem"
expect 0 '' cert export legacy "$scratch/legacy.pem"
grep -q 'BEGIN ENCRYPTED PRIVATE KEY' "$WINCE_SIGN_KEYSTORE/signer/key.pem"
expect 1 'exists' cert generate signer
expect 1 '1–64 ASCII' cert generate ../escaped
expect 1 'Unknown signing profile' cert generate invalid --profile sha1
expect 1 'No signing key' sign "$dll" "$scratch/private.dll" --identity imported
expect 1 'CA identity' sign "$dll" "$scratch/ca.dll" --identity unrelated
chmod 644 "$WINCE_SIGN_PASSWORD_FILE"
expect 1 'private non-symlink' sign "$dll" "$scratch/private.dll" --identity signer
chmod 600 "$WINCE_SIGN_PASSWORD_FILE"
WINCE_SIGN_PASSWORD_FILE="$WINCE_SIGN_ISSUER_PASSWORD_FILE" expect 1 'failed' sign "$dll" "$scratch/wrong.dll" --identity signer
test ! -e "$scratch/wrong.dll"
expect 1 'ARM PE32' verify "$scratch/fixture.txt"

for input in "$exe" "$dll" "$scratch/package.cab"; do
    signed="$scratch/signed.$(basename "$input")"
    expect 1 'signature=unsigned' verify "$input"
    expect 0 'Signed' sign "$input" "$signed" --identity signer
    expect 0 'host_trust=not_requested' verify "$signed"
    expect 1 'host_trust=not_established' verify "$signed" --trust "$scratch/unrelated.pem"
    expect 0 'host_trust=trusted' verify "$signed" --trust "$scratch/issuer.pem"
    expect 0 'signer_identity=matched' verify "$signed" --identity imported
    expect 1 'signer_identity=not_matched' verify "$signed" --identity legacy
    expect 1 'already has an embedded signature' sign "$signed" "$scratch/resigned" --identity signer
    expect 1 'exists' sign "$input" "$signed" --identity signer
done

for input in "$exe" "$dll"; do
    final="$scratch/final.$(basename "$input")"
    WINCE_BUILD_SIGNING=required WINCE_SIGNING_IDENTITY=signer \
        expect 0 'signer_identity=matched' finalize "$input" "$final"
    expect 0 'signer_identity=matched' verify "$final" --identity signer --trust "$scratch/issuer.pem"
    cp "$final" "$scratch/verified-before-failure"
    (
        unset WINCE_SIGN_PASSWORD_FILE
        expect 1 'Set WINCE_SIGN_PASSWORD_FILE' finalize "$input" "$final" --signed --sign-with signer
    )
    cases=$((cases + 1))
    cmp "$final" "$scratch/verified-before-failure"
    WINCE_BUILD_SIGNING=required expect 0 'Unsigned' finalize "$input" "$final" --unsigned
    cmp "$final" "$input"
done

# Keep the artifact digest intact but corrupt the final RSA signature byte
# of the timestamp-free PKCS#7 produced by our signer.
signed="$scratch/signed.$(basename "$dll")"
osslsigncode extract-signature -in "$signed" -out "$scratch/signature.der" >/dev/null
python3 - "$signed" "$scratch/signature.der" "$scratch/bad-signature.dll" <<'PYTEST'
import pathlib
import sys

image, signature, output = map(pathlib.Path, sys.argv[1:])
data, der = image.read_bytes(), signature.read_bytes()
assert data.count(der) == 1
output.write_bytes(data.replace(der, der[:-1] + bytes([der[-1] ^ 1]), 1))
PYTEST
expect 1 'signature=not_verified' verify "$scratch/bad-signature.dll"

# Mutate covered PE .text bytes and an uncompressed CAB payload. These are
# content changes with the original embedded signatures left in place.
python3 - "$scratch/signed.$(basename "$dll")" "$scratch/signed.package.cab" <<'PYTEST'
import pathlib
import sys

for path, marker in zip(map(pathlib.Path, sys.argv[1:]), [b"GSCW", b"cab fixture payload"]):
    data = path.read_bytes()
    assert data.count(marker) == 1
    path.write_bytes(data.replace(marker, b"X" + marker[1:], 1))
PYTEST
expect 1 'signature=not_verified' verify "$scratch/signed.$(basename "$dll")"
expect 1 'signature=not_verified' verify "$scratch/signed.package.cab"
for input in "$dll" "$scratch/package.cab"; do
    signed="$scratch/legacy.$(basename "$input")"
    expect 0 'Signed' sign "$input" "$signed" --identity legacy --profile legacy-ce-sha1
    expect 1 'selected profile' verify "$signed"
    expect 0 'host_trust=trusted' verify "$signed" --trust "$scratch/legacy.pem" --profile legacy-ce-sha1
done
mkdir "$scratch/project-one" "$scratch/project-two"
for project in project-one project-two; do
    cat > "$scratch/$project/.env" <<EOF
WINCE_SIGNING_HOME="$WINCE_SIGN_KEYSTORE"
WINCE_SIGNING_IDENTITY=legacy
WINCE_SIGNING_PROFILE=legacy-ce-sha1
WINCE_SIGN_PASSWORD_FILE=/ignored-project-password
EOF
    cd "$scratch/$project"
    (
        unset WINCE_SIGN_KEYSTORE
        expect 0 'Signed' sign "$dll" "$scratch/$project.dll"
    )
    cases=$((cases + 1))
    expect 0 'host_trust=trusted' verify "$scratch/$project.dll" --trust "$scratch/legacy.pem"
done
cp .env "$scratch/config-original"
printf '%s\n' 'WINCE_SIGNING_HOME=/absent-keystore' 'WINCE_SIGNING_IDENTITY=missing' 'WINCE_SIGNING_PROFILE=invalid' > .env
WINCE_SIGNING_IDENTITY=legacy WINCE_SIGNING_PROFILE=legacy-ce-sha1 \
    expect 0 'Signed' sign "$dll" "$scratch/env.dll"
WINCE_SIGNING_HOME=/absent WINCE_SIGNING_IDENTITY=missing WINCE_SIGNING_PROFILE=invalid \
    expect 0 'Signed' sign "$dll" "$scratch/cli.dll" --signing-home "$WINCE_SIGN_KEYSTORE" --identity legacy --profile legacy-ce-sha1
WINCE_SIGNING_HOME="$WINCE_SIGN_KEYSTORE" WINCE_SIGN_KEYSTORE=/absent \
    expect 0 '' cert export legacy "$scratch/env-home.pem"
cp "$scratch/config-original" .env
printf 'WINCE_SIGN_PASSWORD_FILE=%s\n' "$WINCE_SIGN_PASSWORD_FILE" >> .env
(
    unset WINCE_SIGN_PASSWORD_FILE WINCE_SIGN_KEYSTORE
    expect 1 'Set WINCE_SIGN_PASSWORD_FILE' sign "$dll" "$scratch/no-password.dll"
)
cases=$((cases + 1))
printf '%s signing CLI cases passed\n' "$cases"
