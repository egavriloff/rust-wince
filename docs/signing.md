# Code signing for Windows CE and Windows Mobile

## Architecture

`cargo-wince` owns the host workflow. Its `cert`, `sign`, and `verify` commands
run on Linux or macOS with OpenSSL 3 or newer and osslsigncode with PE and CAB
`extract-data` support (2.8 or newer). The certificate and Authenticode backend
interfaces live under `crates/cargo-wince/src/signing`. OpenSSL creates encrypted
RSA keys and X.509 certificates, verifies PKCS#7 signatures and builds host
chains. osslsigncode writes the embedded signature and computes the
format-specific image or cabinet digest. The Rust glue validates the artifact
and Authenticode content types and compares authenticated and calculated
digests. The tools run with explicit arguments and no shell.

`wince-sys::crypt` declares the CE CryptoAPI boundary. The separate
`wince::certificates` module opens memory or existing named system stores,
imports public DER with an add-new disposition, enumerates public DER and
checks exact DER membership. It dynamically resolves CRYPT32 exports, so a ROM
without the module or a required export can still launch the diagnostic and
report a native error. Handles and contexts are owned until their respective
close or release calls. System writes are explicit and subject to the ROM's
access checks. The diagnostic uses memory writes and read-only system queries.
[CE certificate import API](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms937020(v=msdn.10)),
[CE certificate context](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms937040(v=msdn.10)),
[CE certificate enumeration](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms937636(v=msdn.10)).

| Question | Authority | Result |
| --- | --- | --- |
| Do the covered bytes match the authenticated content? | Host `verify` | `signature=valid`, `unsigned`, or `not_verified` |
| Does the signer chain to the supplied host anchors with the requested host policy? | Host `verify --trust` | `host_trust=trusted` or `not_established` |
| May this package install or this code execute, and at which privilege level? | Device CAB installer, security loader and ROM policy | Measure on the identified ROM. Host output is `device_authorization=not_evaluated`. |

Host chain verification uses the supplied PEM anchors, certificate validity at
host verification time, OpenSSL's generic chain checks and an explicit
code-signing leaf check. The initial backend verifies one primary PKCS#7
signer, uses the Authenticode image digest and reports no timestamp, revocation,
catalog, nested-signature or page-hash validation. `verify` without `--trust`
succeeds on a valid primary signature and prints `host_trust=not_requested`.
An unsigned artifact, a signature that fails verification, or a requested
host trust check that fails returns nonzero. Sign and certificate export
publish new outputs after backend success. The signer rejects already signed
input and checks its own output before publication.

## Profiles and identities

| Profile | Generated certificate signature and Authenticode digest | Host chain strength | Device status |
| --- | --- | --- | --- |
| `modern` (default) | RSA 2048 / SHA-256 | OpenSSL authentication level 2 | ROM acceptance must be measured |
| `legacy-ce-sha1` | RSA 2048 / SHA-1 | OpenSSL authentication level 0 for legacy chains | Explicit compatibility candidate, ROM acceptance must be measured |

Set the profile on generation, signing and verification as needed. The
verification profile controls the expected Authenticode digest and host chain
strength. It does not configure the device. SHA-1 is intended only for a
specific legacy profile that requires it. Each generated leaf has a Code
Signing EKU, digital-signature key usage, and a one-year lifetime. Use a
self-signed leaf for a narrowly scoped test deployment, or a dedicated
self-signed CA and one or more issued leaves. The generated CA is constrained
to issue end entities and has a ten-year lifetime.

Use a private directory on a trusted local filesystem outside the checkout.
The CLI checks private paths for group or other permissions, final-component
symlinks, and repository placement. Passwords are read from private files.
Keep those files separate from encrypted key backups and let the signing
operator or secret manager control access. Use separate passwords for the CA
and the leaf, and keep CA credentials offline when signing artifacts. The
initial backend supports public certificate import and export in PEM or DER.
Imported entries hold only a public certificate.

### Project configuration

Use the same existing host directory across independent checkouts. Copy
[.env.example](../.env.example) to `.env` in the directory where you run
`cargo-wince`, normally the project root. `.env` files are ignored by Git.
The CLI reads that directory's file and recognizes the keys below. Values are literal, can be quoted, and support full-line comments.
The keystore also accepts a leading `~/`. Use an absolute path after that
expansion. The file is never executed as a shell script.

For each setting, precedence is CLI flag, process environment, local
`.env`, then the existing default.

| Setting | CLI | Environment or .env | Default |
| --- | --- | --- | --- |
| Keystore | `--signing-home` | `WINCE_SIGNING_HOME`, with `WINCE_SIGN_KEYSTORE` as a compatibility alias | Required for keystore operations |
| Signer | `sign --identity` or `build --sign-with` | `WINCE_SIGNING_IDENTITY` | Required for signing |
| Profile | `--profile` or `build --sign-profile` | `WINCE_SIGNING_PROFILE` | `modern` |
| Device deployment directory | `cert-manager-shortcuts --device-dir` | `WINCE_DEVICE_DEPLOY_DIR` | Required for Certificate Manager shortcuts |

Use an absolute CE path such as `\WinceTrust` for the deployment directory.
The parser preserves its backslashes as written.

Within each configuration layer, the new home name takes precedence over
the alias. The process environment alias still wins over a project-local
new name. Certificate generation, import and export retain their explicit
positional identity. A build signs only when `--signed-out` is supplied.
Neither configured defaults nor a plain Cargo build turns signing on.

Supply `WINCE_SIGN_PASSWORD_FILE` and, for CA issuance,
`WINCE_SIGN_ISSUER_PASSWORD_FILE` through the process environment. Keep
both credentials and their file settings out of `.env`. The existing
private-path checks still apply to the store, key and password files.

Example on a signing host with the current `cargo-wince` on `PATH`:

```sh
umask 077
export WINCE_SIGN_KEYSTORE="$HOME/.wince-signing"
mkdir -p "$WINCE_SIGN_KEYSTORE"
chmod 700 "$WINCE_SIGN_KEYSTORE"

# Point these at existing mode-0600 files containing one 16–128-character
# ASCII password per file, with no spaces. Provision them outside the checkout.
export WINCE_SIGN_PASSWORD_FILE=/absolute/private/leaf-password
export WINCE_SIGN_ISSUER_PASSWORD_FILE=/absolute/private/ca-password

WINCE_SIGN_PASSWORD_FILE="$WINCE_SIGN_ISSUER_PASSWORD_FILE" \
    cargo wince cert generate release-ca --ca
cargo wince cert generate release --issuer release-ca
cargo wince cert export release-ca release-ca.pem
cargo wince cert export release-ca release-ca.cer --format der
cargo wince cert export release release.cer --format der
cargo wince cert inspect release.cer --format der
```

Record the SHA-256 fingerprint displayed by `cert inspect` before transferring
the public certificate. A recipient can use
`cargo wince cert import publisher release.cer --format der` to retain a public
copy. Only public certificates and signed artifacts leave the signing host.

## Build and package order

For Docker builds, sign on the host after the existing CE strip step. Use the
workspace-built CLI to avoid an older installed copy. On a build machine
with the backend executables and a private key store already available,
`cargo wince build -p hello-wince --release --sign-with release
--signed-out target/wince/bin/hello-signed.exe` performs the same operation
after stripping. Use `--sign-profile legacy-ce-sha1` on the build command
when applicable. Each signed output must have a new path.

For the first consumer, pass the existing unsigned ARM DLL to the signing
command, then give the signed DLL to the project's CAB authoring step. Sign
the final CAB after the packager has included the signed payload and finished
all metadata and setup actions.

```sh
cargo wince sign input/driver.dll staged/driver.dll --identity release
cargo wince verify staged/driver.dll --trust release-ca.pem

# Use the existing Windows CE CAB packager with staged/driver.dll.
cargo wince sign out/installer.cab out/installer-signed.cab --identity release
cargo wince verify out/installer-signed.cab --trust release-ca.pem
```

Use the packager's deployment layout and validate it on the target. A valid
CAB signature covers the CAB. The loader evaluates the extracted executable
and DLL signatures independently. Repack or modify artifacts before signing.
`gcab` in the automated test creates a format fixture. A Windows Mobile
installable CAB needs the application's CE installer metadata and normal
packaging tool.

## Initial trust bootstrap

Windows Mobile has separate execution trust authorities for privileged and
normal code and a Software Publisher Certificate (SPC) store used by the CAB
installer. The installer uses the recognized publisher and associated
permissions to select an installation role. One-tier and two-tier policies,
unsigned-code prompts, and accepted provisioning credentials vary across
OEM and operator configurations. Installing a general TLS root or importing
a certificate into a CryptoAPI store only demonstrates that store operation.
[Microsoft Windows Mobile 6.1 Security Target](https://www.commoncriteriaportal.org/nfs/ccpfiles/files/epfiles/WM6.1_EAL4_ST_1.1.pdf),
[Microsoft Mobile Development Handbook](https://www.behej.com/media/old/docs/Microsoft.Mobile.Development.Handbook.pdf#page=332).

1. Establish an authorized management channel already accepted by the ROM.
   Typical options on development hardware include the Windows Mobile Device
   Security Manager certificate-management workflow with an authorized
   tethered connection. For managed devices, use the OEM/operator's accepted
   provisioning channel and existing Manager credentials. Determine the
   actual security tier and provisioning roles before changing trust.
   [Windows Mobile Device Security Manager workflow](https://wiki.opticonusa.com/techsupport/en/Windows_Mobile_Code_Signing).
2. Through that channel, verify the expected fingerprint and add the public
   anchor or signer to the execution store appropriate to the deployment.
   Provision the publisher and the authorized installation role in SPC when a
   signed CAB is part of the deployment. Validate whether this ROM requires a
   directly trusted leaf or recognizes the issued chain in each store. Record
   the certificates and roles that were installed. Start by testing the
   least-privileged deployment. Use a dedicated test identity for privileged
   checks. [Windows Mobile CAB and provisioning roles](https://www.ptsmobile.com/MC55/mc55-integrator-guide.pdf#page=74).
3. Confirm the new trust using the existing management channel, then launch
   the diagnostic signed with the provisioned identity. Run a read-only
   membership query against a store name and location confirmed for that ROM.
   To test a protected CAB provisioning path, it must be authorized by the
   device's pre-existing policy and signer or management session. A CAB signed
   only with the new identity cannot be relied on to authorize its own trust
   installation. Stock SDK development certificate CABs depend on the target's
   authorization policy.
4. If the ROM disallows the management connection, the required role, or the
   provisioning request, obtain an authorized OEM/operator provisioning route
   before continuing. Record the rejection and keep the original trust
   configuration. Generic Windows CE images can ship a different security
   loader or omit Windows Mobile stores altogether.

## Validation checklist

Run `make test-signing` with OpenSSL, osslsigncode, gcab and Python 3 on the
host. It builds and inspects a fresh ARM EXE and DLL with the pinned SDK and
then exercises disposable-key certificate and signing workflows. For the
memory-store case in the compatibility runner, use
`make wince-test MODULE=certificates PROFILE=<profile>` and collect its JSONL
as described in [compatibility testing](compatibility.md). Generate a
disposable signing identity and export its public certificate as
`memory-fixture.der` with `cargo wince cert export <id> memory-fixture.der
--format der`. Place the DER beside `wince-test.exe`. The case uses a volatile
store and requires no device provisioning.

Use the CERF Windows Mobile 6 Professional ROM first and treat the physical
Windows Mobile 6 Classic reference as a distinct run. Record source revision
and dirty state, pinned compiler and image identity, SHA-256 of every tested
EXE/DLL/CAB, certificate fingerprints, profile, UTC/device time, ROM build and
security policy. Preserve the baseline store state with the authorized
management tool and plan to remove the test certificates with that tool.

- Build the EXE via `cargo wince build -p signing-wince --release` and the DLL
  via `bash tests/signing/build-fixture.sh` inside the SDK, or run
  `make check-ce`. Launch `signing-wince.exe` with no arguments to probe the
  sibling `signing-fixture.dll`. Use a fresh process for each variant and
  remove the previous copy after unloading. Keep the fixture basename
  constant and avoid another DLL with that basename already loaded.
- Make three fixture sets. Use the unsigned build, a signed copy before
  provisioning its signer, and the same signed bytes after provisioning.
  Repeat with each required digest profile. Check the separate EXE-launch
  outcomes by staging unsigned and signed diagnostic executables. Use a
  separately authorized diagnostic to test DLL loads even when the candidate
  EXE fails to start.
- On successful DLL load, require `WinceSigningMarker` to return
  `0x57435347`, require `WinceSigningMissing` to fail lookup, and check
  `FreeLibrary`. Probe a known absent file with
  `load <absolute fixture path>` for a native failure control. Capture
  prompt text and `GetLastError` on each failed call. Loading a known test
  DLL is an execution test. Restrict the probe to this fixture.
- Run `memory "\Storage Card\release.cer"` for invalid, valid and duplicate
  DER handling, and `store <name> <user|machine> <certificate.der>` for an
  exact membership observation. Record unavailable exports and denied store
  access as observed. If system-store writes are in scope, use an authorized
  disposable store and confirm duplicate import, native access errors,
  persistence if intended, and removal using the management channel.
- Run the same unsigned, signed-before-provisioning and signed-after-provisioning
  cases with a benign **installable** Windows Mobile CAB. Hold the payload
  fixed when testing CAB policy and the CAB signer fixed when testing loader
  policy. Record installer prompts, install role if observable, and whether
  the installed DLL still has the expected digest and loader result.
- If privileged operation is required, use an authorized harmless operation
  with independently documented privilege requirements in the target process
  or driver context and record allow/deny outcomes. Successful
  `LoadLibraryW`, a marker return, a host chain result, and store membership
  do not measure execution level. A normal process loading a DLL and the
  device's driver activation path are separate checks. Test the latter in the
  consumer project only after the benign fixture checks.
- Remove test trust with the authorized management channel. Rerun a
  signed-before-provisioning case after the applicable reload or reboot to
  check rollback and trust caching.

| Artifact state | Host expectation | Device observation to record |
| --- | --- | --- |
| Unsigned | `signature=unsigned`, nonzero | Allow, prompt, or deny under current unsigned-code or CAB policy |
| Signed with unprovisioned signer | Valid integrity, trust fails against unrelated host anchors | Allow, prompt, or deny under ROM policy for the unrecognized signer |
| Same signature after authorized provisioning | Valid integrity, trusted against the supplied host anchor | CAB and loader results separately, then actual privilege level if tested |
| Covered data modified | `signature=not_verified`, nonzero | Optional rejection control on a disposable test device |

## Initial evidence

The host suite covers signed EXE, DLL and CAB, unrelated versus matching
anchors, SHA-1 opt-in, covered-byte tampering, private file permissions and
publication failures. The pinned SDK build checks the ARM PE entry points,
CE subsystem, loader imports, test DLL export and certificate ABI layout.
With the pinned Rust/Cargo 1.100.1 SDK, the initial CERF run used Windows
Mobile 6 Professional on Device Emulator 2008 VGA, CE 5.2.1235 platform 3.
Source was `2fc411d11dc03d31d9c5e45dd8d02fa40435351b3dad1326acfc89c3f32c288f-dirty`
and SDK image was
`sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`.
See `target/wince/inspection/manifest.txt` for the full local build record.

| CERF check | Observed result |
| --- | --- |
| Unsigned diagnostic and unsigned DLL | The EXE launched. `LoadLibraryW` succeeded, the marker matched, missing export returned `0x57` and `FreeLibrary` succeeded. |
| SHA-1 DLL, signer never provisioned | The same diagnostic results as the unsigned DLL. This run exercised a permissive loader path. |
| Absent DLL | `LoadLibraryW` failed with `0x7e`. |
| Certificate memory store | The diagnostic rejected invalid DER and a duplicate import and enumerated the one imported certificate. Native runner case `certificates.memory_store.v1` passed, with cleanup confirmed. |
| Local-machine `ROOT`, read-only | Enumerated 17 certificates. The memory fixture had no exact match. |

The diagnostic EXE digest was
`f6df9173ef8a1ca862edd9df98d614270a65f2de59017bef899f39d7b6424545`.
Unsigned and SHA-1 DLL digests were
`c3237b426c73dc6681c4b491383320686338ec53e6878bad03caff88a28dff2f`
and `92aa297f6bc8b8a7c70e624e0ae58b9108147977b45ea65ed0c4e4b78ffa7a59`.
The SHA-1 test signer's SHA-256 fingerprint was
`1C:55:31:B0:54:1A:49:6D:45:F0:B7:BC:8F:0F:B8:8D:A6:AE:BB:A2:92:D6:E9:D8:05:46:5D:27:EE:EA:83:A6`.
The compatibility runner digest was
`cc359a6ba8a34f69d832f4b58da7853abb6f0663ffe8dbcc5516ea1e9f34106b`,
run `00028591` (the earlier build embedded the same DER fixture), with JSONL SHA-256
`8343aa1331fd671e6134c95402f0fc6e1fb0d6148e214da2ed0942ab25bf13d4`.

The CERF run recorded here did not provision execution or SPC trust. A
subsequent iPAQ 214 run confirmed persistent CryptoAPI store writes and
removal. Execution authorization and CAB install policy still require the
controlled physical-device test.

## Certificate Manager follow-up

See the [certificate manager and WM6 bootstrap guide](certificate-manager.md)
for the signed utility, permanent public identity, provisioning requests
and physical acceptance procedure.

The [iPAQ execution trust test](execution-trust.md) gives the bundle build,
the loose EXE and DLL matrix, and the controlled CAB and Normal-leaf
provisioning sequence.
