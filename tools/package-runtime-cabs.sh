#!/usr/bin/env bash
# Run on the signing host with verified inputs from tools/stage-browser.sh.
set -euo pipefail
export LC_ALL=C

if [[ $# != 2 ]]; then
    echo "Usage: $0 <staged browser/TLS inputs> <CAB output directory>" >&2
    exit 2
fi
inputs=$1
out=$2
if [[ -z ${WINCE_SIGN_PASSWORD_FILE:-} || ! -f $WINCE_SIGN_PASSWORD_FILE || ! -r $WINCE_SIGN_PASSWORD_FILE ]]; then
    echo 'Set WINCE_SIGN_PASSWORD_FILE to the readable password file for wince-development.' >&2
    exit 1
fi

readobj=${WINCE_LLVM_READOBJ:-llvm-readobj}
readobj=$(command -v "$readobj")
objdump="$(dirname "$readobj")/llvm-objdump"
command -v "$objdump"
command -v gcab
cargo build --offline --locked -p cargo-wince
cli=$PWD/target/debug/cargo-wince
identity=wince-development
profile=legacy-ce-sha1
mkdir -p "$out"
stage=$(mktemp -d "$out/.wince-cabs.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT

verify() {
    "$cli" verify "$1" --identity "$identity" --profile "$profile"
}

mkdir "$stage/runtime" "$stage/browser"
# Confirm the captured inputs before signing.
(cd "$inputs" && shasum -a 256 -c PE-SHA256SUMS && shasum -a 256 -c ASSET-SHA256SUMS)
for name in wince-tls.dll wince-browser.exe; do
    "$cli" finalize "$inputs/bin/$name" "$stage/$name" --signed \
        --sign-with "$identity" --sign-profile "$profile"
    verify "$stage/$name"
    "$readobj" --file-headers --coff-exports --coff-imports "$stage/$name" > "$stage/$name.pe.txt"
    grep -Fq 'Machine: IMAGE_FILE_MACHINE_ARM (0x1C0)' "$stage/$name.pe.txt"
    grep -Fq 'Magic: 0x10B' "$stage/$name.pe.txt"
    grep -Fq 'Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CE_GUI (0x9)' "$stage/$name.pe.txt"
    grep -Eq 'AddressOfEntryPoint: 0x[1-9A-F][0-9A-F]*[048C]$' "$stage/$name.pe.txt"
done
dll="$stage/wince-tls.dll.pe.txt"
exe="$stage/wince-browser.exe.pe.txt"
grep -Fq 'IMAGE_FILE_DLL' "$dll"
if grep -Fq 'IMAGE_FILE_DLL' "$exe"; then exit 1; fi
diff -u <(printf '%s\n' '1 WinceTlsGetApi' '2 WinceTlsVersion' '3 WinceRuntimeVersion') \
    <(awk '/^Export \{/ {exporting=1} /^}/ {exporting=0}
             exporting && $1=="Ordinal:" {ordinal=$2}
             exporting && $1=="Name:" {print ordinal, $2}' "$dll")
# Catch a DLL that keeps the export names but advertises a different ABI.
# The pinned toolchain emits an ARM leaf returning the constant in r0.
"$objdump" --triple=armv5te --disassemble-symbols=WinceTlsVersion "$stage/wince-tls.dll" > "$stage/tls-abi.txt"
if ! grep -Eq 'mov[[:space:]]+r0, #1$' "$stage/tls-abi.txt" ||
    ! grep -Eq 'bx[[:space:]]+lr$' "$stage/tls-abi.txt"; then
    echo 'wince-tls.dll must advertise ABI 1 for the shared system path.' >&2
    exit 1
fi
diff -u <(printf '%s\n' coredll.dll) \
    <(awk '/^Import \{/ {importing=1} /^}/ {importing=0}
             importing && $1=="Name:" {print tolower($2)}' "$dll" | sort)
diff -u <(printf '%s\n' coredll.dll ws2.dll) \
    <(awk '/^Import \{/ {importing=1} /^}/ {importing=0}
             importing && $1=="Name:" {print tolower($2)}' "$exe" | sort)

version=$(sed -n 's/^runtime version //p' "$inputs/BUILD.txt")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
sed "s/@VERSION@/$version/g" tools/runtime-cab/runtime.xml > "$stage/runtime/_setup.xml"
cp tools/runtime-cab/browser.xml "$stage/browser/_setup.xml"
cp "$stage/wince-tls.dll" "$stage/runtime/runtime.001"
cp "$inputs/ca-bundle.pem" "$stage/runtime/runtime.002"
cp "$inputs/licenses/mbedtls/Mbed-TLS-LICENSE" "$stage/runtime/runtime.003"
cp "$stage/wince-browser.exe" "$stage/browser/browser.001"
cp "$inputs/home.html" "$stage/browser/browser.002"
for license in "$inputs"/licenses/{adler2,miniz_oxide,zune-core,zune-jpeg}/*; do
    printf '\n%s\n\n' "${license#"$inputs/licenses/"}"
    cat "$license"
done > "$stage/browser/browser.003"

for kind in runtime browser; do
    case $kind in
        runtime) name=WinCERuntime ;;
        browser) name=WinCEBrowser ;;
    esac
    # Match the existing WM6 CAB pipeline and check every signed archive member.
    (cd "$stage/$kind" && gcab -c "../$name.unsigned.cab" _setup.xml "$kind".[0-9][0-9][0-9])
    "$cli" sign "$stage/$name.unsigned.cab" "$stage/$name.cab" --identity "$identity" --profile "$profile"
    verify "$stage/$name.cab"
    python3 tools/wince-cab.py extract "$stage/$name.cab" "$stage/$name.extracted"
    diff -r "$stage/$kind" "$stage/$name.extracted"
done
(
    cd "$stage"
    shasum -a 256 WinCERuntime.cab WinCEBrowser.cab > WinCE-CAB-SHA256SUMS
    shasum -a 256 -c WinCE-CAB-SHA256SUMS
    shasum -a 256 wince-tls.dll wince-browser.exe runtime/runtime.002
)
mv "$stage/WinCERuntime.cab" "$stage/WinCEBrowser.cab" "$stage/WinCE-CAB-SHA256SUMS" "$out/"
