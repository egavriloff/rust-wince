#!/bin/bash
# Called in a disposable, offline SDK container with a read-only source tree.
set -euo pipefail
export CARGO_NET_OFFLINE=true
host=$(rustc -vV | sed -n 's/^host: //p')
export "CARGO_TARGET_$(echo "$host" | tr '[:lower:]-' '[:upper:]_')_LINKER=clang-16"
[[ $(rustc -V) == "rustc 1.100.1 "* && $(cargo -V) == "cargo 1.100.1 "* ]]
cd /workspace
cp -R /source/{crates,examples,tests,Cargo.toml,Cargo.lock,rustfmt.toml} .
# CE PASCAL expands to stdcall, ignored by Clang on ARM (base ARM PCS).
clang-16 -target armv5te-unknown-linux-gnueabi -fshort-wchar -Wno-ignored-attributes \
    -D_WIN32_WCE=0x502 -D_WIN32 -D__MINGW32__ -DARM -DUNICODE \
    -isystem /opt/wince/arm-wince-mingw32ce/include -fsyntax-only tests/winsock.c
if [[ $1 == test-host ]]; then
    cargo fmt --all -- --check
    unset WINCE_DEFAULT_ARGS
    export WINCE_SAMPLE=/out/host-fixture.jsonl
    timeout 120s cargo test --offline --locked -p cargo-wince -p wince-macros -p wince-test
    source tests/thread-types.sh
    exit
fi
WINCE_BUILD=$({
    printf "%s\n" "$WINCE_DEFAULT_ARGS" "$WINCE_PROFILE"
    find crates examples tests/wince-test Cargo.* -type f -print0 |
        sort -z | xargs -0 sha256sum
} | sha256sum | cut -d' ' -f1)
export WINCE_BUILD
cargo build --offline --locked --release -p cargo-wince
export PATH="$PWD/target/release:$PATH"
cargo wince build-builtins
cross=arm-wince-mingw32ce
lib=/opt/wince/$cross/lib/libcompiler_builtins.a
mkdir -p target/wince
audit=target/wince/inspection
mkdir "$audit"
$cross-objdump -dr "$lib" > "$audit/builtins.txt"
$cross-nm -u "$lib" > "$audit/undefined.txt"
if grep ' U ' "$audit/undefined.txt" | grep -Ev ' Interlocked(Compare)?Exchange$'; then
    echo "Unexpected builtins dependency" >&2
    exit 1
fi
for helper in val_compare_and_swap_1 val_compare_and_swap_2 val_compare_and_swap_4 lock_test_and_set_4 synchronize; do
    sed -n "/___sync_$helper>:/,/^$/p" "$audit/builtins.txt" > "$audit/$helper.txt"
    count=$(grep -c 'ARM_26.*InterlockedExchange$' "$audit/$helper.txt")
    if [[ $helper == synchronize ]]; then
        test "$count" -ge 1
    else
        if [[ $helper == val_compare* ]]; then test "$count" -ge 3; else test "$count" -ge 2; fi
        grep -q 'ARM_26.*InterlockedCompareExchange$' "$audit/$helper.txt"
    fi
done
if [[ $1 == check-ce ]]; then
    for dir in examples/*; do
        cargo wince build -p "$(basename "$dir")-wince" --release
    done
fi
cargo wince build -p wince-test --release
for exe in target/wince/bin/*.exe; do
    test -s "$exe"
    out="$audit/$(basename "$exe").txt"
    $cross-objdump -p "$exe" > "$out"
    grep -q 'pei-arm-wince-little' "$out"
    grep -Eq "^AddressOfEntryPoint[[:space:]]+0*[1-9a-f]" "$out"
    grep -Eq '^Subsystem[[:space:]]+00000009' "$out"
    entry=$($cross-nm "target/wince/build/$(basename "$exe" .exe)/program.exe" | awk '$3=="entry"{print $1}')
    base=$(awk '$1=="ImageBase"{print $2}' "$out")
    rva=$(awk '$1=="AddressOfEntryPoint"{print $2}' "$out")
    ((16#$entry == 16#$base + 16#$rva && (16#$entry % 4) == 0))
    # Verify the linked entry begins with the alignment thunk.
    $cross-objdump -d --start-address="0x$entry" --stop-address="$((16#$entry + 32))" \
        "target/wince/build/$(basename "$exe" .exe)/program.exe" > "${out%.txt}.entry.txt"
    grep -Eq 'bic[[:space:]]+(r12|ip), r4, #7' "${out%.txt}.entry.txt"
    grep -Eq 'mov[[:space:]]+sp, (r12|ip)' "${out%.txt}.entry.txt"
    grep -qi 'DLL Name: COREDLL.dll' "$out"
    if [[ $exe == */hello-wince.exe ]] && grep -qi 'DLL Name: WS2.dll' "$out"; then
        echo "Unexpected Winsock dependency in hello-wince" >&2
        exit 1
    fi
done
grep -qi 'DLL Name: WS2.dll' "$audit/wince-test.exe.txt"
for name in WSAStartup WSACleanup WSAGetLastError socket closesocket bind listen accept connect recv send shutdown getsockname getpeername \
    getaddrinfo freeaddrinfo sendto recvfrom select ioctlsocket getsockopt setsockopt \
    TlsCall TlsGetValue TlsSetValue CreateThread CreateProcessW TerminateProcess WaitForSingleObject GetExitCodeProcess FlushFileBuffers InterlockedCompareExchange InterlockedExchange; do
    grep -wq "$name" "$audit/wince-test.exe.txt"
done
{
    echo "$WINCE_REVISION $WINCE_BUILD $WINCE_IMAGE $WINCE_PROFILE $WINCE_DEFAULT_ARGS"
    rustc -vV
    cargo -V
    sha256sum target/wince/bin/*.exe
} | tee "$audit/manifest.txt"
cp -R target/wince/. /out/
