# HP iPAQ 214 execution trust test

Use the reference HP iPAQ 214 (PXA310, Windows Mobile 6 Classic, CE 5.2).
The installed development CA in machine ROOT is part of the baseline.
Keep device policy, ROOT, Privileged Execution Trust Authorities and SPC
publisher membership fixed throughout the test.

The loose EXEs use the same ARM build and the DLLs use the same ARMv5TE
fixture. The signed variants use the existing `wince-development` leaf
and the `legacy-ce-sha1` profile. Both CABs carry the same unsigned EXE
and Windows Mobile `_setup.xml` installer metadata. The metadata specifies
one application file and an application-owned directory. The CABs contain
no setup DLL, custom registry operations, certificate writes or autorun.
[Windows Mobile installer metadata](https://forum.ppcgeeks.com/windows-mobile-software/28124-tutorial-making-cabs-without-wince-cab-manager.html).

| Evidence | What it establishes |
| --- | --- |
| Host `signature=valid` | The authenticated digest matches the artifact and the PKCS#7 signature validates. |
| Host `host_trust=trusted` | The signer chains to the supplied development CA under the host's legacy profile. |
| Machine ROOT, execution stores and SPC queries | The certificates present in each device trust authority. The Normal execution store and SPC serve different roles. |
| Device prompts, denial and successful launch/install/load | What the ROM and current security policy actually allow for each operation. |
| `CeGetCurrentTrust` | The running process's OEM trust value. A DLL marker measures successful loading and calling from that process. |

A value of 2 can occur under permissive or one-tier policy. An unchanged
result across the phases can be a valid observation. Host verification
cannot resolve ROM signature compatibility, prompting, or authorization.
[Windows Mobile security target](https://www.commoncriteriaportal.org/nfs/ccpfiles/files/epfiles/WM6.1_EAL4_ST_1.1.pdf).

## 1. Stage and record the baseline

1. Extract the ZIP on the host and run `shasum -a 256 -c SHA256SUMS`
   from the extracted directory. Save the manifest and `desktop/SDK-BUILD.txt`.
   Confirm the leaf DER SHA-256 is
   `39735301713b2e930b8eab5937dc9d025e8863185b0cd6fc04d0f42d6dd4f973`
   and the CA DER SHA-256 is
   `c1a3311041d580581c11d0704ef500571207aeca3a145f8da3420fc77b1f3c6c`.
2. Record the device model, ROM build, current device time and time zone,
   host UTC time and device security tier. Confirm the permanent CA is still
   in machine ROOT. Confirm the device clock is within the test leaf's
   validity interval, 2026-12-29 19:24:49 through 2027-12-29 19:24:49 UTC.
3. Copy the `ExecutionTrust` directory to the configured deployment
   directory. The reference shortcuts target `\WinceTrust\ExecutionTrust`.
   Use a new directory and keep `trust-absent.dll` absent. Keep `desktop/`
   on the host. Check that the **Rust WinCE Execution Trust Probe** app
   and its `WinceTrustCabProbe` installation directory are absent. If either
   exists independently of this run, stop before installing a CAB.
4. Soft reset the iPAQ and reconnect via the already-authorized ActiveSync
   or WMDC connection. With the Windows Mobile SDK tool, submit the read-only
   request from `desktop/` on the Windows host. Save each response separately. Review node-level errors
   and record the Normal, Privileged and SPC inventories, plus the raw
   RAPI (4097), unsigned CAB (4101), unsigned application (4102),
   unsigned prompt (4122) and tier (4123) policy values.
   An OEM/operator Manager inventory is an alternative if
   the tethered query omits a node.
   [Windows Mobile policy settings](https://automation.honeywell.com/content/dam/honeywell-edam/sps/ppr/en-us/public/support/cyber-security-notifications/windows-mobile-6_5-network-security-guide-en.pdf#page=25).
   [RapiConfig usage](https://trackmyhack504.blogspot.com/2013/01/configuring-hackerssecurity-on-windows.html).

   ```bat
   RapiConfig.exe /P /M query.xml
   ```

5. Locate the exact leaf using the uppercase SHA-1 DER thumbprint in
   `install-normal.xml`. Compute it independently with
   `openssl x509 -in desktop/wince-development.der -inform DER -noout -sha1 -fingerprint`
   on the host. A clean comparison requires the leaf to be absent in
   Normal, Privileged and SPC. An existing entry, insufficient visibility or
   a rejected Manager channel allows observations of the current state but
   precludes the controlled provisioning comparison. Preserve existing
   entries and use the accepted OEM/operator channel if provisioning is denied.

## 2. Run the same matrix in every phase

Run in numeric order. Close each dialog before opening the next shortcut.
Record whether a warning appeared, its exact text, your response, whether
execution continued, and any native error or raw trust value. For a test
prompt with an install/run-once option, record the prompt then choose the
one-time action consistently. Avoid persistent publisher or permission
choices. Record an unavailable launcher as blocked for its dependent DLL
cases, and continue with the other launcher if it runs.

| Shortcut | What to record |
| --- | --- |
| **01 Run Unsigned EXE**, **02 Run Signed EXE** | Launch outcome and numeric `CeGetCurrentTrust` with its label. |
| **03 Unsigned Loader Absent DLL**, **06 Signed Loader Absent DLL** | `LoadLibraryW` should fail. Record the native code as the missing-file control. |
| **04 Unsigned Loader Unsigned DLL**, **05 Unsigned Loader Signed DLL**, **07 Signed Loader Unsigned DLL**, **08 Signed Loader Signed DLL** | Loader trust value and `LoadLibraryW` outcome. On success expect `WinceSigningMarker=0x57435347` with `match=true`, failed `WinceSigningMissing` lookup and successful `FreeLibrary`. Record all native errors shown. |
| **09 Install Unsigned CAB**, **10 Install Signed CAB** | Observe installer prompts and result. Choose **Device** if asked and use the same location each time. If installed, open `trust-cab-probe.exe` from the installed `WinceTrustCabProbe` folder, normally under Program Files. Record its independent launch and trust value. If possible, copy that file back and compare its SHA-256 with the loose unsigned EXE. |

Run **03–08** in numeric order even if the table groups controls together.
An inconclusive or unexpected DLL result should include the DLL path and
export output. For each CAB, close the installed application, then use
**Settings → System → Remove Programs** to remove only **Rust WinCE Execution
Trust Probe** (the display may omit the provider). Confirm the application
entry and installed file are gone before the next CAB. If cleanup fails or a
failed install leaves files, record the state and pause the CAB comparisons.
The wceload shortcuts request CAB retention. If a CAB is consumed, restore its
same verified bytes from the ZIP before the next run. [Wceload options](https://docs.advancedinstaller.com/wince-winmobile-wceload.html).

## 3. Provision Normal and repeat

After the complete baseline, confirm the management channel can perform
rollback and the security tier is understood. On a one-tier ROM, the Normal
store may confer full process trust. If that is outside the authorized test
scope, finish with baseline observations. From `desktop/`, apply only the
Normal leaf request through the pre-authorized Manager channel.

```bat
RapiConfig.exe /P /M install-normal.xml
RapiConfig.exe /P /M query.xml
```

Require a positive response and confirm the exact leaf was added to
`Unprivileged Execution Trust Authorities`. Compare the reply with the
baseline for the policy, Privileged and SPC nodes. If provisioning fails or
its result is ambiguous, confirm inventory before any retry and use only
the accepted OEM/operator channel. The request addresses one leaf by SHA-1
thumbprint and supplies its public DER. It has no policy, Privileged or SPC
writes. [CertificateStore CSP provisioning example](https://device.report/m/04522a8ec8cb16e74f32132fe0cd0ad9b19dcbadb8fb9049221d28b10d36b307.pdf#page=91).

Soft reset after confirmation, reconnect and run `query.xml` again. Confirm
the leaf persists in Normal. Repeat **01–10** with the same files and fresh
processes. A signed CAB can still fail if the unchanged SPC or
installer policy does not authorize it.

## 4. Roll back and repeat

If and only if this run added the exact Normal leaf, use the same Manager
channel to remove it. Verify the leaf is absent again and compare all
queried policy and store values with the baseline.

```bat
RapiConfig.exe /P /M remove-normal.xml
RapiConfig.exe /P /M query.xml
```

Soft reset, reconnect, query again and confirm that the leaf stays absent
and the permanent CA is still visible in machine ROOT. Repeat **01–10**
under the same conditions to detect cached or persistent effects.
Remove any remaining test CAB installation through **Remove Programs**,
then delete only the `ExecutionTrust` staging directory created for this
run. Keep the public ZIP, manifests, Manager responses and result log on
the host. If rollback cannot be confirmed, record the outstanding state and
use the authorized Manager channel to resolve it before declaring completion.

Use one result row per shortcut per phase. Attach the native dialog text
or a screenshot and the saved Management CSP responses.

| Phase | Shortcut | Prompt and response | Launch / load / install | Trust value or native error | Marker / installed digest / cleanup |
| --- | --- | --- | --- | --- | --- |
| Baseline / Normal / rollback | 01–10 | | | | |

## Rebuild on the host

Run the pinned SDK `tests/sdk.sh check-ce` workflow with an isolated output
directory. From the project root on the signing host, use the existing
`.env` keystore and deployment settings. Supply the existing development
leaf password file through `WINCE_SIGN_PASSWORD_FILE`. The build wrapper
uses Cargo, Python 3, OpenSSL, osslsigncode, gcab, shasum and Info-ZIP.
The command creates a new checksummed directory and a sibling ZIP.

```sh
bash tools/package-execution-trust.sh <isolated-check-ce-output> target/wm6-execution-trust
```
