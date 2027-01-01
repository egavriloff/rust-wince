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
    -isystem /opt/wince/arm-wince-mingw32ce/include -fsyntax-only tests/winsock.c tests/callbacks.c tests/ui.c tests/signing/crypt.c tests/browser/ffi.c
# Check actual callable names, including the two optional SIP lookups.
symbols=$(arm-wince-mingw32ce-nm /opt/wince/arm-wince-mingw32ce/lib/libcoredll.a |
    awk '$2 == "T" { print $3 }')
while read -r name; do
    grep -Fxq "$name" <<< "$symbols" || { echo "Missing CE symbol $name" >&2; exit 1; }
done < <(sed -n 's/^API(\([^,]*\),.*/\1/p' tests/ui.c)
# CE documents CertEnumSystemStore, although the bundled wincrypt.h omits it.
crypt_symbols=$(arm-wince-mingw32ce-nm /opt/wince/arm-wince-mingw32ce/lib/libcrypt32.a |
    awk '$2 == "T" { print $3 }')
for name in CertOpenStore CertCloseStore CertEnumSystemStore CertGetNameStringW CertDeleteCertificateFromStore CertControlStore CertGetCertificateContextProperty CryptHashCertificate; do
    grep -Fxq "$name" <<< "$crypt_symbols"
done
aygshell_symbols=$(arm-wince-mingw32ce-nm /opt/wince/arm-wince-mingw32ce/lib/libaygshell.a |
    awk '$2 == "T" { print $3 }')
grep -Fxq DMProcessConfigXML <<< "$aygshell_symbols"
for name in CeGetCurrentTrust RegOpenKeyExW RegQueryValueExW RegCloseKey FindFirstDevice FindNextDevice; do
    grep -Fxq "$name" <<< "$symbols"
done
if [[ $1 == test-host ]]; then
    cargo fmt --all -- --check
    cargo check --offline --locked --workspace
    cargo check --offline --locked --workspace --all-targets
    unset WINCE_DEFAULT_ARGS
    export WINCE_SAMPLE=/out/host-fixture.jsonl
    timeout 120s cargo test --offline --locked -p cargo-wince -p wince-macros -p wince-test -p wince-ui -p ui-gallery-wince -p signing-wince -p rust-smoke-wince -p wince-tls-test -p wince-tls-client -p wince-web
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
# Pinned helper shapes. Verify both branch destinations, not just the
# number of relocations. A mismatch has a separate fenced return block.
for helper in val_compare_and_swap_{1,2,4} lock_test_and_set_{2,4} \
              fetch_and_add_{1,4} fetch_and_sub_4 synchronize; do
    sed -n "/___sync_$helper>:/,/^$/p" "$audit/builtins.txt" > "$audit/$helper.txt"
    awk -v helper="$helper" '
        $3 == "ldr" { load = $1; read_at = NR }
        $3 == "bne" && !cas { mismatch = $4 ":" }
        $3 == "bne" && cas { retry = $4 ":" }
        $2 == "ARM_26" && $3 == "InterlockedCompareExchange" { cas = NR }
        $2 == "ARM_26" && $3 == "InterlockedExchange" { barrier[++n] = NR }
        $3 == "pop" && /pc}/ { ret[++r] = NR }
        $1 == mismatch && mismatch { target = NR }
        END {
            if (helper == "synchronize")
                exit !(n == 1 && r == 1 && barrier[1] < ret[1])
            if (!load || retry != load || !(barrier[1] < read_at && read_at < cas &&
                    cas < barrier[2] && barrier[2] < ret[1])) exit 1
            if (helper ~ /^val_compare/)
                exit !(n == 3 && r == 2 && ret[1] < target &&
                    target < barrier[3] && barrier[3] < ret[2])
            exit !(n == 2 && r == 1 && !mismatch)
        }
    ' "$audit/$helper.txt" || { echo "Unexpected ARM atomic paths: $helper" >&2; exit 1; }
done
if [[ $1 == check-ce ]]; then
    bash tests/signing/build-fixture.sh --unsigned
    for dir in examples/*; do
        package="$(basename "$dir")-wince"
        # TLS DLL requires a separately pinned external C archive.
        if [[ $package == wince-tls-wince ]]; then continue; fi
        if [[ $package == wince-tls-test-wince ]]; then package=wince-tls-test; fi
        if [[ $package == wince-browser-wince ]]; then package=wince-browser; fi
        options=()
        if [[ $package == ui-gallery-wince || $package == wince-browser ]]; then options+=(--hi-res); fi
        if [[ $package == rust-smoke-wince ]]; then options+=(--dll "$dir/exports.def"); fi
        cargo wince build -p "$package" --release --unsigned "${options[@]}"
    done
fi
cargo wince build -p wince-test --release --unsigned
# Inspect the actual linked instructions, before stripping local names.
# Reject prologue/epilogue drift in every selected instance, including r9.
check_callbacks() {
    local package=$1
    shift
    local output="$audit/$package.callbacks.txt"
    "$cross-objdump" -d "target/wince/build/$package/program.exe" |
        awk '/^[0-9a-f]+ <.*(10trampoline|11window_proc|9exception|3abi(3wnd|4echo|6worker))[^>]*>:/ && !/_body/ { show=1 }
             show {print}
             /^$/ {show=0}' > "$output"
    for name in "$@"; do grep -q "<.*$name.*>:" "$output"; done
    awk '
        BEGIN { split("e1a0c00d e92d4ff0 e1a0400d e3c45007 e1a0d005 e92d5000 bl e1a0d004 e8bd4ff0 e12fff1e", ins) }
        />:$/ { i=0; next }
        NF == 0 { if (i != 10) exit 1; next }
        { i++; if (i == 7 ? $3 != "bl" : $2 != ins[i]) exit 1 }
        END { if (i != 10) exit 1 }
    ' "$output" || { echo "Unexpected ARM callback in $package" >&2; exit 1; }
}
check_callbacks wince-test 10trampoline 9exception 3abi3wnd 3abi4echo 3abi6worker
if [[ $1 == check-ce ]]; then
    check_callbacks dialog-wince 11window_proc
    check_callbacks ui-gallery-wince wince_ui6native11window_proc
    check_callbacks wince-browser wince_ui6native11window_proc
fi
"$cross-objdump" -d target/wince/build/wince-test/program.exe |
    sed -n '/3abi6invoke>:/,/^$/p; /3abi12checked_send>:/,/^$/p' > "$audit/abi-callers.txt"
# Thumb bx pc and nop, decoded as a single word by the ARM disassembler.
thumb=$(awk '$2 == "46c04778" { sub(/:$/, "", $1); print $1 }' "$audit/abi-callers.txt")
test -n "$thumb"
"$cross-objdump" -d -M force-thumb --start-address="0x$thumb" --stop-address="$((16#$thumb + 4))" \
    target/wince/build/wince-test/program.exe > "$audit/abi-thumb.txt"
grep -Eq 'bx[[:space:]]+pc' "$audit/abi-thumb.txt"
grep -q 'bl.*<SendMessageW>' "$audit/abi-callers.txt"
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
if [[ $1 == check-ce ]]; then
    smoke_exe="$audit/dll-smoke-wince.exe.txt"
    smoke_dll="$audit/rust-smoke-wince.dll.txt"
    smoke_image=target/wince/build/rust-smoke-wince/program.dll
    "$cross-objdump" -p target/wince/bin/rust-smoke-wince.dll > "$smoke_dll"
    "$cross-objdump" -d "$smoke_image" > "$audit/rust-smoke-wince.dll.instructions.txt"
    "$cross-objdump" -d target/wince/build/dll-smoke-wince/program.exe > "$audit/dll-smoke-wince.exe.instructions.txt"
    grep -q 'pei-arm-wince-little' "$smoke_dll"
    grep -Eq '^Magic[[:space:]]+010b' "$smoke_dll"
    grep -Eq '^Subsystem[[:space:]]+00000009' "$smoke_dll"
    grep -Eq '^[[:space:]]+DLL$' "$smoke_dll"
    grep -Eq '^Entry 5 [0-9a-f]*[1-9a-f][0-9a-f]* [0-9a-f]*[1-9a-f][0-9a-f]* Base Relocation Directory' "$smoke_dll"
    grep -wq HIGHLOW "$smoke_dll"
    entry=$("$cross-nm" "$smoke_image" | awk '$3=="dll_entry"{print $1}')
    base=$(awk '$1=="ImageBase"{print $2}' "$smoke_dll")
    rva=$(awk '$1=="AddressOfEntryPoint"{print $2}' "$smoke_dll")
    ((16#$entry == 16#$base + 16#$rva && (16#$entry % 4) == 0))
    diff -u <(printf '%s\n' RustSmokeAdd RustSmokeTransform RustSmokeVersion) \
        <(awk '/^\[Ordinal\/Name Pointer\] Table$/ { names=1; next }
                !NF { names=0 }
                names { print $NF }' "$smoke_dll")
    if grep 'DLL Name:' "$smoke_exe" "$smoke_dll" | grep -vi 'COREDLL.dll'; then exit 1; fi
    for name in LoadLibraryW GetProcAddressW FreeLibrary GetLastError GetModuleFileNameW FlushFileBuffers; do
        grep -wq "$name" "$smoke_exe"
    done
    for name in CreateProcessW WaitForSingleObject GetExitCodeProcess TerminateProcess FlushFileBuffers \
        LoadLibraryW GetModuleHandleW GetProcAddressW FreeLibrary RegOpenKeyExW RegQueryValueExW RegCloseKey FindClose; do
        grep -wq "$name" "$audit/signing-wince.exe.txt"
    done
    if grep -Eq '\bFind(First|Next)Device\b' "$audit/signing-wince.exe.txt"; then
        echo "Device Manager queries must resolve at runtime" >&2
        exit 1
    fi
    browser="$audit/wince-browser.exe.txt"
    for name in StretchDIBits GlobalMemoryStatus LoadLibraryW GetProcAddressW WS2.dll; do
        grep -Fwq "$name" "$browser"
    done
    gallery="$audit/ui-gallery-wince.exe.txt"
    grep -Eq '^MajorSubsystemVersion[[:space:]]+5$' "$gallery"
    grep -Eq '^MinorSubsystemVersion[[:space:]]+2$' "$gallery"
    grep -q 'CEUX' "$gallery"
    grep -q 'HI_RES_AWARE' "$gallery"
    if grep 'DLL Name:' "$gallery" | grep -vi 'COREDLL.dll'; then exit 1; fi
    for name in BeginPaint EndPaint DrawTextW GetTextExtentExPointW PeekMessageW MsgWaitForMultipleObjectsEx SetCapture GetWindowTextW SetWindowTextW CreateFontIndirectW SystemParametersInfoW; do
        grep -wq "$name" "$gallery"
    done
fi
grep -qi 'DLL Name: WS2.dll' "$audit/wince-test.exe.txt"
for name in WSAStartup WSACleanup WSAGetLastError socket closesocket bind listen accept connect recv send shutdown getsockname getpeername \
    GetExitCodeThread SendMessageW CreateWindowExW RegisterClassW UnregisterClassW DefWindowProcW DestroyWindow \
    getaddrinfo freeaddrinfo sendto recvfrom select ioctlsocket getsockopt setsockopt \
    TlsCall TlsGetValue TlsSetValue CreateThread CreateProcessW TerminateProcess WaitForSingleObject GetExitCodeProcess FlushFileBuffers InterlockedCompareExchange InterlockedExchange; do
    grep -wq "$name" "$audit/wince-test.exe.txt"
done
{
    echo "$WINCE_REVISION $WINCE_BUILD $WINCE_IMAGE $WINCE_PROFILE $WINCE_DEFAULT_ARGS"
    rustc -vV
    cargo -V
    sha256sum target/wince/bin/*.exe
    if [[ $1 == check-ce ]]; then sha256sum target/wince/bin/*.dll; fi
} | tee "$audit/manifest.txt"
cp -R target/wince/. /out/
