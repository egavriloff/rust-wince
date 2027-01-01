# WinCE Runtime for Windows Mobile 6

Install `WinCERuntime.cab` on the **device**, then install
`WinCEBrowser.cab` and launch **WinCE Browser** from **Programs**.
The Runtime and Browser have separate package identities with provider
**Rust WinCE** in **Settings → System → Remove Programs**.

| Package | Owned paths |
| --- | --- |
| WinCE Runtime | `\Windows\wince-tls.dll`, `\Program Files\WinCERuntime\ca-bundle.pem`, and the Mbed TLS license in the Runtime directory |
| WinCE Browser | Browser executable, home page and license notices under the selected Browser install directory, plus its Programs shortcut |

The Runtime records `Version` and `TlsAbi` under
`HKLM\Software\Rust WinCE\WinCERuntime`. Wceload owns the installation
records and uninstall operations. The Runtime's fixed paths target Windows
Mobile 6 and CE 5.2 on the ARMv5TE reference profiles. The project DLL uses
its own filename and the shared PEM is read by the application. This
installation requires no changes to Microsoft system TLS or certificate
stores.

## Build and sign

Use the pinned SDK image from [SDK setup](../README.md), the existing
[wince-development keystore and password-file setup](signing.md), Python 3,
`gcab`, `shasum`, `osslsigncode` and LLVM's `llvm-readobj` and
`llvm-objdump` on the signing host. Set `WINCE_LLVM_READOBJ` to an absolute
path when LLVM is outside `PATH`. Keep both LLVM tools in the same directory. Use a fresh input directory for each release.

```sh
make test-host
make check-ce
bash tools/fetch-tls-source.sh

work=$(mktemp -d "$PWD/target/runtime-release.XXXXXXXX")
bash tools/build-tls.sh "$work/tls"
# Use the release's archived Mozilla CA input and record its SHA-256.
bash tools/prepare-browser-ca.sh /absolute/path/to/archived-mozilla-ca.pem "$work/ca-bundle.pem"
bash tools/stage-browser.sh target/wince "$work/tls" "$work/ca-bundle.pem" "$work/inputs"

# Export WINCE_SIGN_PASSWORD_FILE as described in the signing guide.
make runtime-cabs CAB_INPUTS="$work/inputs"
(cd target && shasum -a 256 -c WinCE-CAB-SHA256SUMS)
```

The [curl CA archive](https://curl.se/docs/caextract.html) publishes the Mozilla
extraction. Pin the source snapshot and its digest in the release evidence
and keep the isolated build manifests. To reproduce the initial Runtime
release, the archived Mozilla input has SHA-256
`e356a5219f234da64b8589947e3a6f1ed9fc0906358c8d354d804bf3c0ff2f12`, and the
prepared PEM has SHA-256
`fb1fa87b3ead58b3e855ff985f4a7df652f39881a9e7d42c383391de2d8de07a`.
The preparation tool checks certificates with the production CA loader.
Keep the device clock correct for certificate validity checks.

The signing gate checks the staged inputs, verifies the signed ARM CE PEs
and both CABs against `wince-development` with `legacy-ce-sha1`, checks
imports, export ordinals and the advertised TLS ABI, and compares each complete signed CAB payload
with its staging directory. It publishes only after both packages pass.
The signing backend and CAB creation times can affect output bytes. Use the
published checksum manifest for the exact artifacts transferred to the device.

## Rust API and ABI policy

Use the workspace crate `wince-tls-client` and call
`Module::open_installed()`, `resolve()`, `check_abi()`, then `initialize()`.
The explicit path is `\Windows\wince-tls.dll`. The loader checks CE's
module path before resolving exports and rejects a different directory,
including CE returning an existing module with the same basename. The module
reference outlives every borrowed export, TLS runtime and connection.
`Module::path()` and `Module::runtime_version()` expose what was actually
loaded. `wince-http::Client::installed()` also selects the shared CA path.

Use `Module::open` with a trusted absolute path for development deployments.
The Browser's explicit `--portable` flag selects this mode, with the
companion DLL and PEM beside the EXE. The installed Browser shortcut selects
the system Runtime. A missing or unreadable installation, a mismatched
DLL path, missing exports and an incompatible ABI each produce a diagnostic.

TLS ABI 1 freezes the two discovery exports, their ordinals (GetApi 1,
Version 2), the table size and field order, calling conventions, callback
lifetimes, structure layouts and status semantics. Keep
`WinceTlsVersion() == 1` and `WinceTlsGetApi(1)` compatible under the existing
`wince-tls.dll` filename. Add optional functionality through new exports,
with new ordinals. `WinceRuntimeVersion` is an example, at ordinal 3.
It returns a packed Runtime release version, with a 16-bit major, 8-bit minor
and 8-bit patch. The Rust client tolerates an older ABI 1 DLL without this
version export and reports the version as unavailable. Future incompatible
ABIs need a different DLL basename, installation ownership and loader
contract. Extend the Runtime CAB XML and its package checks for additional
libraries, and keep their ownership in the Runtime CAB.

## Update and uninstall

Use a maintenance window for Runtime replacement. Fully exit the Browser
and all applications using it. A WM6 window close may leave a process running,
so soft-reset the device if there is any doubt. Keep dependent applications
closed, remove the old Runtime through **Remove Programs**, install the
new Runtime on the device, then confirm the loaded path, Runtime version
and ABI with a smoke test before reopening applications. Keep the previously
verified CAB for rollback. If Wceload reports a skipped or locked file,
stop, reset without relaunching the clients and complete removal before
installing again. The supported procedure uses cold replacement. The
loader holds the installed DLL open for shared reads while the module is
in use. CE file sharing denies writes and deletion on that open file.
The installer relies on Wceload for errors and for uninstall bookkeeping.
[Windows CE DeleteFile behavior](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms923961(v=msdn.10)).

Remove the Browser independently through **Remove Programs**. Its CAB owns
only browser files and the Programs shortcut. Windows Mobile's package
registration does not track project-level Runtime dependencies. Before
removing the Runtime, exit dependent processes and keep its CAB available.
An installed Browser reports the missing Runtime on its next launch and
works again after reinstallation. Local Browser bookmarks and reports may
remain as user-generated files in the Browser directory.

## CERF and HP iPAQ 214 checklist

Use the [CERF profile](emulator.md) for a disposable installation and the
HP iPAQ 214 with Windows Mobile 6 Classic for physical validation. Transfer
copies of the CABs because Wceload can consume the input. Verify the SHA-256
of the source copies and record the ROM, OS build, EXE, DLL and CAB digests.
Use the device's existing developer trust configuration and keep any trust
or installation rejection as a test result.

1. With the Runtime absent, install and launch the Browser from **Programs**.
   Confirm the message asks for `WinCERuntime.cab`. On the disposable
   guest, place a portable DLL beside the Browser and repeat to check that
   the installed launch still reports the missing Runtime.
2. Install the Runtime on the device. Confirm both registrations, the
   listed paths and the Programs shortcut. Launch the Browser and open
   `https://www.google.com/`. Record actual DLL path, Runtime version,
   TLS ABI, negotiated protocol and cipher, and certificate verification
   from **Info** or `browser-report.txt`.
3. Separately sign and deploy `wince-tls-test.exe` from the TLS build, with
   no sibling DLL. Launch it through a CE shortcut with `--hold-installed`
   to run a backend self-test and keep the module open until the dialog is
   dismissed. If a browser diagnostic is needed concurrently, switch to
   the Browser and load an HTTPS page. Compare the loaded paths and
   versions in both reports. `--installed` runs the same diagnostic
   without holding the module.
4. In a disposable CERF guest, attempt Runtime removal while the probe
   holds the DLL and observe Wceload's handling of the busy file. Close
   the probe, soft-reset, perform the documented update workflow and
   repeat the two-app check. A release test can use consecutive ABI 1
   builds with different Runtime versions. Do not interrupt replacement
   on the iPAQ.
5. On a disposable guest test the version check with an ABI 2 fixture.
   Build the fixture in a separate local copy by setting
   `WINCE_TLS_ABI` to `2u` in the C header and running the isolated TLS
   build. Sign the resulting fixture PE using the same developer identity.
   With all clients closed and the Runtime removed, stage the fixture at
   the fixed DLL path for this negative test. Confirm the Browser reports
   actual ABI 2 and expected ABI 1 before using the function table.
   Remove the fixture and reinstall the real package before proceeding.
6. Remove the Browser. Check that the shortcut is gone and the Runtime
   files and registration remain. Run the independent probe again. Then
   reinstall the Browser, remove the Runtime with both apps closed, and
   confirm the missing-Runtime message. Reinstall the Runtime and recheck.

To sign the standalone diagnostic from the above build, use the same
password-file environment and the workspace-built CLI.

```sh
target/debug/cargo-wince finalize "$work/tls/bin/wince-tls-test.exe" \
    "$work/wince-tls-test.exe" --signed --sign-with wince-development \
    --sign-profile legacy-ce-sha1
target/debug/cargo-wince verify "$work/wince-tls-test.exe" \
    --identity wince-development --profile legacy-ce-sha1
```

## Verification

The Runtime and Browser CAB checks are separate from the earlier portable
browser TLS run reported for the iPAQ 214. See [the Browser guide](browser.md)
for historical portable build and emulator evidence.

| Level | Evidence |
| --- | --- |
| Implemented | Fixed-path loading and returned-path validation, ABI discovery and table checks, Runtime version reporting, independent packages, portable mode and guarded replacement procedure. |
| Host-tested | 129 Rust cases on the pinned SDK and 18 Python tests. The loader tests cover ABI 2, null table entries and version formatting. Installer tests check owned paths and shortcut metadata. The packaging gate rejected the signed ABI 2 fixture. |
| Cross-compiled and linked | Fresh isolated ARMv5TE builds. Signed PE32 ARM CE GUI images have aligned entry points, the expected COREDLL and Winsock imports, and preserved TLS export ordinals. Checked both CAB signatures, SHA-256 digests and complete archive payloads. |
| Emulator-tested | Both packages installed and registered on CERF. The Programs shortcut launched the Browser. The Browser reported the missing Runtime before installation and after removal, and rejected actual TLS ABI 2. The Browser loaded Runtime 1.0.0 from `\Windows\wince-tls.dll` while the independent probe held the same DLL open. Wceload requested a restart to finish removing the busy DLL. Removing the Browser preserved Runtime registration and the probe passed again. Cold replacement with the 1.0.1 test CAB preserved ABI 1 and the probe reported 1.0.1 after reinstallation. With the virtual Ethernet adapter installed, the reinstalled Browser opened `https://example.org/` on 1.0.1 with HTTP 200, verified TLS 1.3 and ChaCha20-Poly1305-SHA256. The ROM displayed its generic previous-version message after installation. |
| Physical-device-tested | Pending for these CABs. The earlier portable iPAQ run belongs to its own deployment. |

The SDK used Rust and Cargo 1.100.1, Rust commit `20ddd0171`, with image
`sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`
from source `dbc424ead4d9b7922e3872bb180310f894f9e130225ef7c5dc1d65b073d5ffe1-dirty`.
The signing CLI used the macOS host toolchain, Rust and Cargo 1.101.0.
The build manifests with source tree digests and unsigned PE digests are
in `target/runtime-cab-inputs/BUILD.txt`. The CAB checksums are in
`target/WinCE-CAB-SHA256SUMS`.

| Signed payload | SHA-256 |
| --- | --- |
| `wince-browser.exe` | `054c8fb208846166de97ffa8ad3263c7149e2689c934387abb1c0978915c7701` |
| `wince-tls.dll` | `31dc5ac051a29f730f796fd7457928d0a812719ad1c45ae14fa63d0436fcf4af` |
| `WinCEBrowser.cab` | `ee00924529fe7a1113f4c9489f54adf5369801d2a00d3384a29054e2e9f2b0e1` |
| `WinCERuntime.cab` | `930bdc7321bb761354b7bbb330e327d069a08ed58f15608faa8aa2a9c7548cf0` |

CERF used Device Emulator 2008 VGA, PXA270, Windows Mobile 6 Professional
CE 5.2 build 1235. ROM SHA-256 was
`a63fc18bc78ad2dcef33252eaf501e681214139b40cda5876dc77a7e754851f6`.
The standalone signed probe SHA-256 was
`8665695222adeb993ed0989b6a6723bea1a5faa43d18863e7f686fa8172569b2`.
The 1.0.1 test CAB SHA-256 was
`8b2dba1121cdf913ded2c575f8e7bc939e960d9a4457e9b4e5912d9abf156c2d`.
The ABI 2 test CAB SHA-256 was
`13b5d4ee800fe1a5905b8061158cbe3dde3b45f945c4f300974f9d90788f958b`.
Runtime screenshots and extracted probe reports are in `target/runtime-cerf/`. The concurrent
browser report showed a successful loader check followed by DNS error
10050 while the virtual CF occupied the adapter slot.
