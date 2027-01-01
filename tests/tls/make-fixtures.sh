#!/usr/bin/env bash
# Generate disposable TLS credentials. Only the four public PEMs are embedded
# in the CE diagnostics. Keep generated keys out of deployment bundles.
set -euo pipefail
umask 077
[[ $# == 1 && ! -e $1 && ! -L $1 ]]
mkdir "$1"
cd "$1"
cat > extensions.cnf <<'CONFIG'
[ca]
default_ca = local
[local]
database = index.txt
serial = serial
new_certs_dir = .
default_md = sha256
policy = names
[names]
commonName = supplied
[root]
basicConstraints = critical,CA:true,pathlen:0
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
[leaf]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = DNS:tls.example.test
[cn_only]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
CONFIG
touch index.txt
echo 'unique_subject = no' > index.txt.attr
echo 1000 > serial
for root in ca other-ca; do
    openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
        -subj "/CN=WinCE TLS diagnostic fixture $root" -keyout "$root.key" -out "$root.csr"
    openssl x509 -req -in "$root.csr" -signkey "$root.key" -days 1 -out "$root-bootstrap.pem"
    openssl ca -batch -selfsign -notext -config extensions.cnf -extensions root \
        -keyfile "$root.key" -cert "$root-bootstrap.pem" -in "$root.csr" -out "$root.pem" \
        -startdate 160101000000Z -enddate 450101000000Z
done

openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
    -subj /CN=tls.example.test -keyout server.key -out server.csr
for item in server expired cn-only; do
    start=200101000000Z
    end=440101000000Z
    extensions=leaf
    if [[ $item == expired ]]; then start=170101000000Z; end=180101000000Z; fi
    if [[ $item == cn-only ]]; then extensions=cn_only; fi
    # The same public key intentionally appears in these disposable leaf fixtures.
    openssl ca -batch -notext -config extensions.cnf -extensions "$extensions" \
        -keyfile ca.key -cert ca.pem -in server.csr -out "$item.pem" \
        -startdate "$start" -enddate "$end"
done
