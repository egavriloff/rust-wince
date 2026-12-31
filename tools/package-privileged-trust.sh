#!/usr/bin/env bash
# Package the existing leaf and host-verified diagnostic executables.
set -euo pipefail
export LC_ALL=C

mode=trust
case ${1:-} in
    --persistence) mode=persistence; shift ;;
    --provisioning) mode=provisioning; shift ;;
esac
if [[ $# != 2 && ! ($mode == provisioning && $# == 3) ]]; then
    echo "Usage: $0 [--persistence|--provisioning] <isolated SDK check-ce output> <new bundle directory> [existing signed manager EXE for --provisioning]" >&2
    exit 2
fi
build=$1
bundle=${2%/}
archive=$bundle.zip
signed_manager=${3:-}
for output in "$bundle" "$archive" "$archive.sha256"; do
    if [[ -e "$output" || -L "$output" ]]; then
        echo "Choose a new bundle path: $output exists" >&2
        exit 2
    fi
done

cargo build --offline --locked -p cargo-wince
cli=$PWD/target/debug/cargo-wince
stage=$(mktemp -d "$(dirname -- "$bundle")/.privileged-trust.XXXXXXXX")
stage=$(cd -- "$stage" && pwd -P)
trap 'rm -rf -- "$stage"' EXIT
package=$stage/bundle
deploy=$package/Deploy
mkdir -p "$deploy" "$package/Host"

source_names=(cert-manager-wince.exe)
device_names=(cert-manager-signed.exe)
if [[ $mode == trust ]]; then
    source_names+=(signing-wince.exe)
    device_names+=(WiFiDriverValidation/WiFi-Device-Diagnostic.exe)
fi
(
    cd -- "$build"
    : > "$stage/sdk-sha256"
    for name in "${source_names[@]}"; do
        awk -v file="target/wince/bin/$name" '$2 == file {
            sub("target/wince/", "", $2)
            printf "%s  %s\n", $1, $2
        }' inspection/manifest.txt >> "$stage/sdk-sha256"
    done
    [[ $(wc -l < "$stage/sdk-sha256") -eq ${#source_names[@]} ]]
    shasum -a 256 -c "$stage/sdk-sha256"
)

"$cli" cert export wince-development "$deploy/wince-development.der" --format der
"$cli" cert export wince-development-ca "$package/Host/wince-development-ca.pem"
if [[ $mode == provisioning ]]; then
    # Keep only the existing exact-DER, read-only Certificate Manager shortcut.
    "$cli" privileged-trust-shortcuts "$stage/shortcuts"
    cp "$stage/shortcuts/List Privileged.lnk" "$deploy/"
    python3 tools/wm6-provision.py "$deploy/wince-development.der" "$stage/provisioning" \
        --store privileged --cab
    mkdir "$package/Rollback"
    cp "$stage/provisioning/install-privileged.cab" "$deploy/"
    cp "$stage/provisioning/remove-privileged.cab" "$package/Rollback/"
    cp "$stage/provisioning/"{install,remove}-privileged.xml "$package/Host/"
    guide=docs/wm6-provisioning.md
elif [[ $mode == persistence ]]; then
    "$cli" cert export wince-development-ca "$deploy/root-control.der" --format der
    "$cli" privileged-persistence-shortcuts "$deploy"
    guide=docs/privileged-persistence.md
else
    "$cli" privileged-trust-shortcuts "$deploy"
    guide=docs/privileged-trust.md
fi

profile=legacy-ce-sha1
signer=wince-development
for index in "${!source_names[@]}"; do
    executable=$deploy/${device_names[$index]}
    source_exe=$build/bin/${source_names[$index]}
    if [[ -n $signed_manager ]]; then
        cp -- "$signed_manager" "$executable"
        osslsigncode remove-signature -in "$executable" -out "$stage/unsigned.exe"
        cmp "$stage/unsigned.exe" "$source_exe"
    else
        "$cli" sign "$source_exe" "$executable" --identity "$signer" --profile "$profile"
    fi
    printf '\n%s\n' "$(basename -- "$executable")"
    "$cli" verify "$executable" --identity "$signer" --profile "$profile" \
        --trust "$package/Host/wince-development-ca.pem"
done

cp "$build/inspection/manifest.txt" "$package/Host/SDK-BUILD.txt"
if [[ $mode == provisioning ]]; then
    cp "$build/inspection/cert-manager-wince.exe.txt" "$package/Host/CERT-MANAGER-PE.txt"
fi
cp "$guide" "$package/DEVICE-TEST.md"
(
    cd -- "$package"
    files=(DEVICE-TEST.md Host/* Deploy/*.exe Deploy/*.der Deploy/*.lnk)
    if [[ $mode == provisioning ]]; then
        files+=(Deploy/install-privileged.cab Rollback/remove-privileged.cab)
    elif [[ $mode == trust ]]; then
        files+=(Deploy/WiFiDriverValidation/*)
    fi
    shasum -a 256 -- "${files[@]}" > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
    zip -q -X "$stage/public.zip" "${files[@]}" SHA256SUMS
)
unzip -tq "$stage/public.zip"
mv -- "$package" "$bundle"
mv -- "$stage/public.zip" "$archive"
(
    cd -- "$(dirname -- "$archive")"
    name=$(basename -- "$archive")
    shasum -a 256 -- "$name" | tee "$name.sha256"
)
