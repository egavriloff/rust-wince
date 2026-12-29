# Windows Mobile 6 certificate manager and trust bootstrap

The standalone ARMv5TE manager uses `wince::certificates` and the existing
diagnostic text dialog. Launch without arguments for current process trust
and user/machine store names. The management core uses CryptoAPI directly
through runtime-resolved CRYPT32 exports. The command interface accepts public
X.509 DER. Use the existing host CLI to convert or inspect PEM and DER.

| Command | Behavior |
| --- | --- |
| `stores` | Enumerate system store names separately for current user and local machine |
| `diagnostics` | Report the raw `CeGetCurrentTrust` value when available |
| `create-store <user\|machine> <store>` | Explicitly create a new system store, then close and reopen it to check access |
| `list <user\|machine> <store>` | List subject, issuer, DER size and current enumeration index |
| `export <user\|machine> <store> <index> <new.der>` | Write one public certificate to a new file. A write failure may leave partial output. |
| `import <user\|machine> <store> <file.der>` | Add one public certificate to an existing store. Duplicates are errors. |
| `remove <user\|machine> <store> <exact.der>` | Require an exact DER match and explicit Yes with No as the default. Reopen and check the same bytes after confirmation. |
| `memory <file.der>` | Exercise import, inspection and exact removal in a volatile store |

Store availability, writable locations and loader authorization depend on
the ROM. Export indices describe the enumeration at the time of export.
Verify the exported fingerprint before relying on it. Use exact DER for
removal, since names and indices are unsuitable identity keys. An undiscovered
export or native denial is reported to the operator. Names use the Unicode
CryptoAPI export. The bundle includes a read-only desktop policy query for
policy state that the process trust API does not expose.

## Host identity and public bundle

The host keystore is `~/.wince-signing` with private directories and
encrypted `key.pem` files for both identities. Password files are separate
from the identity entries in its private `credentials` directory. Back up
encrypted keys and credentials separately. Keep the CA credentials offline
when practical. Keep keys and password files on the host.

| Identity | SHA-256 fingerprint (hex) | UTC validity |
| --- | --- | --- |
| `wince-development-ca` | `c1a3311041d580581c11d0704ef500571207aeca3a145f8da3420fc77b1f3c6c` | 2026-12-29 19:24:49 through 2036-12-26 19:24:49 |
| `wince-development` | `39735301713b2e930b8eab5937dc9d025e8863185b0cd6fc04d0f42d6dd4f973` | 2026-12-29 19:24:49 through 2027-12-29 19:24:49 |

Both are RSA-2048 with legacy SHA-1 certificate signatures. The leaf has
Code Signing EKU. Retain the CA across authorized leaf renewals and review
the device clock before testing. The PEM and DER exports, signed ARM EXE,
XML requests, test fixture and checksums are in `target/wm6-trust`.
The device needs only the public materials. The CA PEM is the host
verification anchor. The provisioning request pins the **leaf** directly.

## Deferred execution-trust procedure

Keep this procedure for a separately authorized test. The `WinceTest`
validation uses the existing device policy and leaves the installed Root CA in place.

Windows Mobile has separate Privileged and Unprivileged Execution Trust
Authorities and a separate SPC publisher store used for CAB/CPF installation.
The normal store can still confer privileged execution on a one-tier device.
Record the actual tier and role in the device management tool before deciding
whether that behavior is acceptable. A general ROOT import only changes that
store. Neither CryptoAPI membership nor a successful CAB install determines
the execution privilege. The provisioning node names below are CSP names,
and their visibility as named CryptoAPI stores is ROM-dependent.
[Windows Mobile security model and stores](https://www.behej.com/media/old/docs/Microsoft.Mobile.Development.Handbook.pdf#page=332),
[CertificateStore provisioning example](https://manualzz.com/doc/1649724/motorola-mc3100-r-integrator-manual).

1. On the iPAQ 214 record the actual ROM, date/time, security configuration
   and existing Manager connection. Use a Windows host with a functioning,
   already-authorized ActiveSync or WMDC connection and the Windows Mobile
   SDK `RapiConfig.exe`, or the existing OEM/enterprise management channel.
   Save the baseline responses from `RapiConfig.exe /P /M query.xml`.
   Inspect the returned XML for authorization and per-node errors. Use the
   device security manager's inventory if a query node is unsupported.
   [RapiConfig usage](https://trackmyhack504.blogspot.com/2013/01/configuring-hackerssecurity-on-windows.html).
2. Compare the leaf fingerprint with the table and establish that the exact
   leaf is absent before installing. If policy and tier permit the Normal
   trust test, apply `RapiConfig.exe /P /M install-normal.xml` through the
   same authorized connection. Query again and confirm the exact leaf is
   present. The XML identifies the leaf using its uppercase SHA-1 DER
   thumbprint as the CSP node key and carries its public DER in Base64.
   It contains no policy write, privileged store entry or SPC entry.
3. If tethered provisioning is denied, use the OEM/operator's accepted
   Manager channel. An OEM-authorized CPF containing the same XML is an
   alternative when the existing installer policy and SPC role accept it.
   The new signer cannot authorize its own bootstrap. The signed manager
   is a loose EXE, so this workflow needs no new SPC entry. Test privileged
   execution separately with an explicitly authorized dedicated signer in
   Privileged Execution Trust Authorities. No privileged provisioning
   artifact is supplied for this development leaf.
4. Save the original device responses. For rollback, if this test added the
   leaf, apply `RapiConfig.exe /P /M remove-normal.xml` via the same
   authorized channel and query again. Leave an entry that predates the test
   in place. If trust is cached, compare after a fresh process and the ROM's
   documented refresh or restart procedure.

## Refresh and deploy the public bundle

Set the device directory in the project-local `.env`. The current iPAQ 214
uses the following setting, with literal backslashes.

```dotenv
WINCE_DEVICE_DEPLOY_DIR=\WinceTrust
```

From the project root, refresh the shortcuts, this guide, the SHA-256
manifest and `target/wm6-trust-public.zip`. The script packages the existing
public materials in `target/wm6-trust` and only builds the host tool if Cargo
needs to. It uses `shasum` and Info-ZIP `zip`. For another output location,
pass the bundle directory and optionally the ZIP path as positional arguments.

```sh
bash tools/refresh-wm6-trust.sh
(cd target/wm6-trust && shasum -a 256 -c SHA256SUMS)
unzip -t target/wm6-trust-public.zip
```

To target a different device directory for one refresh, set the process
environment for that invocation. Single quotes preserve the backslashes
in a POSIX shell.

```sh
WINCE_DEVICE_DEPLOY_DIR='\Storage Card\Wince Trust' bash tools/refresh-wm6-trust.sh
```

For shortcuts alone, run the following command and supply the host output
directory. An optional `--device-dir` overrides the environment and `.env`.
For a checksummed bundle, use the refresh script with the same device setting
to update the manifest.

```sh
cargo run --offline --locked -p cargo-wince -- cert-manager-shortcuts target/wm6-trust
```

Copy `cert-manager-signed.exe`, `disposable-test.der`,
`wince-development-ca.der` and the eleven `.lnk` files from the verified host
bundle to the configured directory on the device. Keep the provisioning XML
on the desktop for separately authorized tests. Refreshing the bundle
requires no device connection or signing credentials.

| Shortcut | Operation |
| --- | --- |
| Diagnostics | Report the current process trust value |
| List Stores | Enumerate current-user and local-machine system store names |
| List Machine ROOT | Inspect local-machine ROOT |
| List User ROOT | Inspect current-user ROOT |
| Memory Test | Import, inspect and remove the disposable certificate in memory |
| Import Root CA | Import the permanent development CA into local-machine ROOT |
| Create Test Store | Explicitly create and reopen the new current-user `WinceTest` system store |
| Import Test Certificate | Import the disposable DER into current-user `WinceTest` |
| List Test Store | Inspect current-user `WinceTest` |
| Remove Test Certificate | Remove the exact disposable DER from current-user `WinceTest` after confirmation |
| Remove Root CA | Remove the exact CA DER from local-machine ROOT after confirmation |

## Why WinceTest must exist before import

`CertStore::system` passes the Unicode system provider and the requested
location with `CERT_STORE_OPEN_EXISTING_FLAG` (0x4000). Read-only opens
add `CERT_STORE_READONLY_FLAG` (0x8000). List, export, import and remove
all use open-only semantics, so a mistyped store name fails without creating
a store. `CertStore::create_system` uses the same provider with
`CERT_STORE_CREATE_NEW_FLAG` (0x2000) and write access. CE documents a
failure when the store already exists. The manager closes the create handle
and reopens the store with the open-only flag to check that it is accessible
by name. The ROM controls custom-store support and permissions.
[Windows CE CertOpenStore provider and flags](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms883897(v=msdn.10)),
[Windows CE 5.0 system store creation](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms937684(v=msdn.10)),
[Microsoft flag constants](https://source.dot.net/System.Security.Cryptography/src/runtime/src/libraries/Common/src/Interop/Windows/Crypt32/Interop.CertStoreFlags.cs.html).

The original persistent import reported `NotFound (os error 2) (native
0x00000002)`. A missing current-user `WinceTest` is consistent with the
open-only flag. The old message could also have come from the earlier DER
file open, and the CE provider can propagate native errors. The new
manager identifies the command and file path, and the certificate API
reports the failing step, store location and name, and original native
code when present. A failed open never triggers a create attempt.

## Confirmed physical-device results

The operator reported the following on the HP iPAQ 214 reference device
(PXA310, Windows Mobile 6 Classic, CE 5.2). The exact ROM build and on-device
file hash were not recorded. The prior public bundle EXE digest is below.

- The signed manager launched and `CeGetCurrentTrust` returned
  `2 (OEM_CERTIFY_TRUST)` for that process. Machine ROOT enumeration worked.
- The two original shortcuts required manual path corrections. The operator
  subsequently confirmed that the regenerated shortcuts launched with the
  configured `\WinceTrust` paths.
- Importing the permanent CA into `machine/ROOT` succeeded. The stock
  Windows Mobile certificate manager showed subject `wince-development-ca`,
  self-signed issuer, and validity from 2026-12-29 through 2036-12-26. The
  certificate remained present after a soft reset.
- Memory certificate import, inspection and exact removal passed. Persistent
  disposable import into `user/WinceTest` failed with native `0x00000002`.

## Pending on-device WinceTest validation

1. Deploy the refreshed signed EXE and shortcuts. Run **Memory Test** to
   verify that the disposable DER is readable. Run **List Test Store**
   before creation and record its full error if the store is absent.
2. Run **Create Test Store** if the dedicated current-user store is absent.
   Run **List Test Store** in a new process and confirm the store is empty
   before importing. Try creation again and require a failure while the
   existing store stays accessible. If creation or reopening fails, record
   the failing step, native code and ROM build. Keep the fixture in memory
   until a writable, non-trust store is confirmed.
3. Run **Import Test Certificate**, list it from a new process and try a
   duplicate import. Use `export user WinceTest <index> <new.der>` to verify
   exact bytes and rejection of an existing output. After a soft reset, list
   the fixture again. Run **Remove Test Certificate**, verify that No
   retains it and Yes removes it, then list again from a new process.
   Both removal commands match exact input DER bytes and default to No.
4. Use **List Machine ROOT** for read-only inspection of the already
   installed CA. Leave that CA and device security settings in place.
   Execution-trust validation remains deferred. The observed value of 2
   describes the current process. The authorized before/after procedure is
   needed to determine which policy or store authorized the launch.

## Build and verification record

Build with `cargo wince build -p cert-manager-wince --release` in the
pinned SDK. With the existing host keystore and leaf credential configured,
use `cargo wince sign` and `cargo wince verify --trust`, both with
`--profile legacy-ce-sha1`. Recreate XML with
`python3 tools/wm6-provision.py <leaf.der> <new-directory>`.

- Source `faa143d052348a651784d2ab51f47d93fef8190c589a887d5b8f5651e5105dd1-dirty`,
  image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`,
  Rust/Cargo 1.100.1, clang-16. The isolated evidence is in
  `target/cert-manager-check`.
- Header checks covered the name and delete signatures. The bundled header
  omits the system-store enumeration declaration, so the CE documentation
  and `libcrypt32.a` symbol informed that dynamic binding. Linked ARM
  disassembly shows the thunk copying argument five from the original SP,
  aligning SP and restoring r4–r11/LR. ROM callback ABI and symbol
  availability still require execution.
- Host checks passed 83 Rust cases, eight Python cases, seven type rejections,
  and 49 existing signing CLI cases. All examples and the runner cross-built.
  Manager PE32 ARM WinCE, subsystem 9, entry RVA 0x1000, COREDLL only.
  The signed PE SHA-256 is
  `127caa6e68307d69e0fd1be6314edac3d0a8f46da20ddfc2f6019ca4d9437886`.
  The existing CLI returned `signature=valid` and `host_trust=trusted`.
- Those build and host-trust results apply to the prior signed artifact.
  No CERF run of that signed manager has been recorded.

### Shortcut refresh verification

- The host deployment tooling at `6fab254` passed `make test-host` with
  Rust/Cargo 1.100.1 in the SDK image above. Results were 90 Rust cases,
  eight Python cases and seven expected type rejections.
- All 20 manifest entries verified for the refreshed public bundle. A second
  host refresh using `\Storage Card\Wince Trust` verified path quoting and
  length prefixes for all ten shortcuts. Both refreshes preserved the
  existing signed EXE, certificate exports and XML byte for byte.
- The deployment changes are host-only. The signed CE binary is the existing
  build identified above. CERF and physical runs of the regenerated shortcuts
  remain pending.

### Explicit-store build and verification

- The isolated pinned SDK run used source
  `d11e66f45045255cb49eb245dca3a6e5ea7aa28726fcb3c1e6090be7f466fad1-dirty`
  with the store changes in `48cb3a8`. The build ID is
  `88caf9fff50411767df7e109300458f3ed9ebcf2b939e8a1e6512eb3f6fe84f2`.
  It used the image above, Rust/Cargo 1.100.1 and clang-16.
- `make test-host` passed 92 Rust cases, eight Python cases and seven
  expected type rejections. The host CryptoAPI fixture checks the exact
  create, open and read-only flags, duplicate rejection, handle release and
  preservation of the original native error. The SDK's bundled
  `wincrypt.h` omits the low-word store flag macros. The existing C
  declarations and CRYPT32 library symbols were checked separately.
- The all-example CE build and compatibility runner linked in
  `target/cert-store-check.YI23oopV`. The fresh manager is ARM PE32,
  subsystem 9, entry RVA 0x1000 with COREDLL as its only static import.
  Emitted ARM assembly contains both the create-only and open-only flags.
  The pinned compiler emitted its existing `strict-align` feature warning.
- Signed EXE SHA-256
  `7257d8edb92099935caec9b8f388f0eb54228d30bca67704fde70796e514822d`.
  Host verification returned `signature=valid` and `host_trust=trusted`.
  The embedded leaf DER matched the prior public leaf byte for byte.
  CERF and physical runs of this new executable remain pending.
