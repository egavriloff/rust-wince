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

## Physical tests

1. Verify bundle checksums and put `cert-manager-signed.exe`,
   `disposable-test.der` and the two read-only test shortcuts in
   `\Storage Card\WM6Trust`. Adjust shortcut paths and counts for a
   differently named card. Before provisioning, try a fresh launch if
   current policy allows it and record allow, prompt or denial. After
   provisioning, launch the identical EXE and record the prompt and
   `CeGetCurrentTrust`. A launch was also possible on the earlier permissive
   CERF ROM for an unsigned diagnostic, so launch alone cannot establish
   that the new signer was trusted. [CE shortcut format](https://developer.toradex.com/windows-ce/knowledge-base/shortcut/).
2. Open `Memory Test.lnk`. Require import, subject/issuer inspection,
   removal and a second missed removal to succeed in the memory store.
   Open `List Machine ROOT.lnk` to exercise read-only inspection. Record
   emitted store names and unavailable exports or locations. For diagnostics,
   compare the reported trust level with the desktop policy inventory.
3. For write acceptance use an existing disposable store confirmed by the
   management operator. Invoke the manager's `import`, `list`, `export`
   and `remove` commands using an authorized CE launcher or a CE text
   shortcut whose first line is `<ASCII command length>#<full command>`.
   Pass `"\Storage Card\WM6Trust\disposable-test.der"` to import and removal.
   Check duplicate import, exact export bytes, prevention of overwrite,
   No leaving the entry in place, Yes removing it, and absence after a new
   process. Do not write to execution, SPC, ROOT or personal stores for
   this fixture exercise. If the ROM provides no writable disposable store,
   record that limitation and retain the memory-test result.
4. Roll back the Normal entry if added by this test, then repeat the launch
   observation. Record ROM build, EXE SHA-256, store, policy query, prompt,
   native error, trust value and whether rollback was confirmed.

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
- New manager execution, provisioning, persistent store operations and
  device authorization remain pending on CERF and physical iPAQ.
