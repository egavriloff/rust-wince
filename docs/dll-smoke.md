# Rust DLL smoke test for Windows Mobile 6

`dll-smoke-wince.exe` resolves the exports of its sibling `rust-smoke-wince.dll`
at runtime. It loads the DLL by absolute path and passes UTF-16 names to the CE
`GetProcAddressW` export, which is the Unicode form of CE's `GetProcAddress`.
Keep the shipped pair together in a dedicated writable application directory.
The EXE writes and syncs each diagnostic line to `dll-smoke-report.txt` as
it runs and releases the loaded module on both successful and failing checks.

## C ABI version 1

The DLL uses undecorated names, fixed-width arguments and base ARM PCS with
an eight-byte-aligned stack at export calls. The DLL loader entry takes the
three arguments of `BOOL WINAPI DllMain(HINSTANCE, DWORD, LPVOID)` and returns
TRUE for all notifications. The entry implementation only returns a constant.

```c
#include <stdint.h>

uint32_t RustSmokeVersion(void);
uint32_t RustSmokeAdd(uint32_t left, uint32_t right);
int32_t RustSmokeTransform(uint8_t *buffer, uint32_t len, uint32_t capacity);
```

`RustSmokeVersion` returns 1. `RustSmokeAdd` wraps modulo 2³².
`RustSmokeTransform` XORs the first `len` bytes in place with a repeating
`01 02 04 08` mask and returns 0. It returns -2 if `len > capacity` or
`len > 16`, and -1 for a null pointer with an otherwise valid nonzero length.
A zero-length call succeeds even with NULL. Rejected calls leave memory
untouched. The caller owns the buffer and supplies an exclusive initialized
writable range for the duration of a valid nonempty call. The capacity argument
is a caller-provided bound. The DLL does not retain the pointer.

## Build and inspect

Run `make check-ce` with the pinned SDK image. The isolated SDK workflow
builds the compatibility runner and all examples and inspects the PE files.
The two example build commands can also run separately in the SDK with the
host linker from the [SDK setup](../README.md#build-an-application) and a
workspace-built `cargo-wince` on PATH.

```sh
cargo wince build -p rust-smoke-wince --release --unsigned \
    --dll examples/rust-smoke/exports.def
cargo wince build -p dll-smoke-wince --release --unsigned
```

`--dll <exports.def>` links the staticlib package as an ARM CE DLL, uses
`dll_entry` as its entry point and asks the linker to export the names in
the definitions file. Build intermediates for both packages are under
`target/wince/build/`. `check-ce` captures the headers and linked disassembly
under `target/wince/inspection/`.

## Sign and package

Run this on the signing host from the workspace root with the existing
`wince-development` identity and `WINCE_SIGN_PASSWORD_FILE` set in the
process environment. Pass the fresh `check-ce` output directory with
`bin/` and `inspection/manifest.txt`. For `make check-ce`, the output
directory is `target/wince`.

```sh
bash tools/package-dll-smoke.sh target/wince target/RustDllSmoke
```

The script verifies the two input digests before signing, finalizes both PEs
with `--signed --sign-with wince-development --sign-profile legacy-ce-sha1`,
and runs `cargo wince verify` for the exact identity and profile on each
signed PE. It publishes the deploy directory after both verifications succeed.
The directory contains the two signed binaries, `SHA256SUMS`, and the short
[device procedure and expected output](../examples/dll-smoke/DEVICE-TEST.txt).
Run it on the already provisioned HP iPAQ 214 and return the diagnostic report
with the ROM and binary digests.
