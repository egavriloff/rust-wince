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

## Bootstrap with the authorized desktop channel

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

From the project root, refresh the shortcuts, this guide and the SHA-256
manifest in the existing host bundle. The command uses the public materials
already in the bundle and only builds the host tool if Cargo needs to.

```sh
bash tools/refresh-wm6-trust.sh
(cd target/wm6-trust && shasum -a 256 -c SHA256SUMS)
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
`wince-development-ca.der` and the ten `.lnk` files from the verified host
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
| Import Test Certificate | Import the disposable DER into current-user `WinceTest` |
| List Test Store | Inspect current-user `WinceTest` |
| Remove Test Certificate | Remove the exact disposable DER from current-user `WinceTest` after confirmation |
| Remove Root CA | Remove the exact CA DER from local-machine ROOT after confirmation |

The persistent fixture shortcuts require an existing writable, non-trust
system store named `WinceTest` under the current user. Confirm its existence
and purpose with the management operator before testing. Both removal
commands compare the exact input DER and default the Yes/No prompt to No.
Machine ROOT import is an explicit operator action. Execution-store
provisioning is a separate desktop procedure.

## Physical-device results and pending validation

The operator reported these results on the HP iPAQ 214 reference device
(PXA310, Windows Mobile 6 Classic, CE 5.2). The exact ROM build and on-device
file hash were not recorded. The host bundle EXE digest is recorded below.

- The signed Certificate Manager launched. `CeGetCurrentTrust` returned
  `2 (OEM_CERTIFY_TRUST)` for that process.
- System ROOT enumeration and the Memory Test passed. The memory test
  exercised import, inspection and exact removal.
- Both original shortcuts initially failed because their hardcoded paths
  did not match the device. `List Machine ROOT.lnk` and `Memory Test.lnk`
  passed after the executable and certificate paths were corrected manually.

The regenerated shortcuts still need a device run. Persistent store writes,
exact-removal confirmation and rollback, and the effect of execution-trust
provisioning also remain pending. A trust value of 2 reports the observed
process state. Establishing what authorized the launch requires policy and
before/after evidence under the authorized desktop procedure above.

1. For the persistent fixture, first list `WinceTest` and establish that the
   exact fixture is absent. Import it, list it from a new process and try a
   duplicate import. Use `export user WinceTest <index> <new.der>` to verify
   exact bytes and rejection of an existing output. At removal, verify that
   No retains it and Yes removes it, then list again from a new process. If
   no writable `WinceTest` is available, record the native error or missing
   store and retain the memory-test result.
2. Test the dedicated machine ROOT actions only when authorized. Verify the
   CA fingerprint above, record whether the CA was already present, and
   list the store after import. If this test added it, use the exact CA
   removal shortcut and list ROOT again to confirm rollback.
3. For execution trust, launch the identical EXE before and after the
   separately authorized Normal-store procedure above. Record whether each
   launch allowed, prompted or denied execution and the trust value when it
   launched. Roll back the Normal entry if this test added it, then repeat
   the launch observation. Record ROM build, EXE SHA-256, store, policy
   query, prompt, trust value, native error and rollback result.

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
- No CERF run of the signed manager has been recorded. The physical iPAQ
  observations and remaining device checks are listed above.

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
