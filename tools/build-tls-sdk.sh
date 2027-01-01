#!/usr/bin/env bash
# Runs inside a disposable pinned SDK with /source, /vendor and /out mounted.
set -euo pipefail
export LC_ALL=C CARGO_NET_OFFLINE=true
host=$(rustc -vV | sed -n 's/^host: //p')
export "CARGO_TARGET_$(echo "$host" | tr '[:lower:]-' '[:upper:]_')_LINKER=clang-16"
[[ $(rustc -V) == "rustc 1.100.1 "* && $(cargo -V) == "cargo 1.100.1 "* ]]
cd /workspace
cp -R /source/{crates,examples,tests,native,Cargo.toml,Cargo.lock,rustfmt.toml} .
archive=mbedtls-3.6.8.tar.bz2
digest=bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b
(cd /vendor && printf '%s  %s\n' "$digest" "$archive" | sha256sum -c -)
tar -xf -
backend=$PWD/mbedtls-3.6.8
native=$PWD/native/wince-tls
cross=arm-wince-mingw32ce
cargo build --offline --locked --release -p cargo-wince
export PATH="$PWD/target/release:$PATH"
mkdir -p target/wince/tls-native
obj=$PWD/target/wince/tls-native
flags=(
    -target armv5te-unknown-linux-gnueabi -march=armv5te -marm -mfloat-abi=soft
    -mno-unaligned-access -ffixed-r9 -fshort-wchar -fno-pic -fno-pie
    -ffreestanding -fno-stack-protector -fno-unwind-tables -fno-asynchronous-unwind-tables
    -fdata-sections -Os -Werror=implicit-function-declaration -Wno-ignored-attributes
    -D_WIN32_WCE=0x502 -D_WIN32 -D__MINGW32__ -DARM -DUNICODE -DWINCE_TLS_CE
    -isystem "/opt/wince/$cross/include" -I"$native" -I"$backend/include"
    -D'MBEDTLS_CONFIG_FILE="config.h"' -include "$native/platform.h"
)
objects=()
for source in "$backend"/library/*.c "$native"/{engine,heap,platform_ce}.c; do
    stem=$(basename "$source" .c)
    clang-16 "${flags[@]}" -S "$source" -o "$obj/$stem.s"
    cargo-wince convert-asm "$obj/$stem.s" "$obj/$stem-ce.s"
    "$cross-as" -march=armv5te -o "$obj/$stem.obj" "$obj/$stem-ce.s"
    objects+=("$obj/$stem.obj")
done
"$cross-ar" crs "$obj/mbedtls-ce.a" "${objects[@]}"
cargo wince build -p wince-tls --release --unsigned --dll examples/wince-tls/exports.def \
    --native-archive "$obj/mbedtls-ce.a"
cargo wince build -p wince-tls-test --release --unsigned
mkdir /out/bin /out/inspection
cp target/wince/bin/{wince-tls.dll,wince-tls-test.exe} /out/bin
cp "$backend/LICENSE" /out/Mbed-TLS-LICENSE
for name in wince-tls.dll wince-tls-test.exe; do
    package=${name%.*}
    pe="/out/inspection/$name.pe.txt"
    "$cross-objdump" -p "/out/bin/$name" > "$pe"
    grep -q 'pei-arm-wince-little' "$pe"
    grep -Eq '^Magic[[:space:]]+010b' "$pe"
    grep -Eq '^Subsystem[[:space:]]+00000009' "$pe"
    grep -Eq '^Entry 9 00000000 00000000' "$pe"
    entry_name=entry
    if [[ $name == *.dll ]]; then entry_name=dll_entry; fi
    entry=$("$cross-nm" "target/wince/build/$package/program.${name##*.}" |
        awk -v name="$entry_name" '$3 == name {print $1}')
    base=$(awk '$1 == "ImageBase" {print $2}' "$pe")
    rva=$(awk '$1 == "AddressOfEntryPoint" {print $2}' "$pe")
    ((16#$entry == 16#$base + 16#$rva && (16#$entry % 4) == 0))
    "$cross-objdump" -d "target/wince/build/$package/program.${name##*.}" > "/out/inspection/$name.arm.txt"
done
dll=/out/inspection/wince-tls.dll.pe.txt
exe=/out/inspection/wince-tls-test.exe.pe.txt
grep -Eq '^[[:space:]]+DLL$' "$dll"
grep -wq HIGHLOW "$dll"
diff -u <(printf '%s\n' WinceRuntimeVersion WinceTlsGetApi WinceTlsVersion) \
    <(awk '/^\[Ordinal\/Name Pointer\] Table$/ {names=1; next} !NF {names=0} names {print $NF}' "$dll")
diff -u <(printf '%s\n' COREDLL.dll) <(awk '/DLL Name:/ {print $NF}' "$dll")
diff -u <(printf '%s\n' COREDLL.dll WS2.dll) <(awk '/DLL Name:/ {print $NF}' "$exe" | sort)
for name in GetModuleHandleW GetProcAddressW GetSystemTime SystemTimeToFileTime FileTimeToSystemTime \
    HeapAlloc HeapFree InterlockedCompareExchange InterlockedExchange; do
    grep -wq "$name" "$dll"
done
for name in LoadLibraryW GetProcAddressW FreeLibrary FlushFileBuffers WSAStartup WSACleanup \
    GlobalMemoryStatus getaddrinfo connect ioctlsocket select send recv; do
    grep -wq "$name" "$exe"
done
"$cross-objdump" -dr "$obj/engine.obj" > /out/inspection/engine.coff.txt
"$cross-objdump" -dr "$obj/platform_ce.obj" > /out/inspection/platform_ce.coff.txt
cp "$obj"/{engine,platform_ce}-ce.s /out/inspection
{
    printf 'source %s\nimage %s\nupstream SHA256 %s\n' "$WINCE_REVISION" "$WINCE_IMAGE" "$digest"
    version=$(awk '$2=="WINCE_RUNTIME_VERSION" {print $3}' "$native/runtime_version.h")
    [[ $version =~ ^0x[0-9a-fA-F]{8}$ ]]
    printf 'runtime version %d.%d.%d\n' "$((version >> 16))" "$(((version >> 8) & 255))" "$((version & 255))"
    printf 'source tree SHA256 '
    find crates examples native tests Cargo.toml Cargo.lock -type f -print0 |
        sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1
    rustc -vV
    clang-16 -v 2>&1
    sha256sum /out/bin/wince-tls.dll /out/bin/wince-tls-test.exe | sed 's@  /out/@  @'
} > /out/inspection/manifest.txt
