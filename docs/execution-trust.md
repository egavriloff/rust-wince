# HP iPAQ 214 execution trust runner

Use the reference HP iPAQ 214 (PXA310, Windows Mobile 6 Classic, CE 5.2).
The earlier manual EXE, DLL and CAB workflow was exercised on the iPAQ.
Its outcomes were not captured reliably enough to establish authorization.
Use this runner to record the comparison under the device's current
configuration. The permanent development CA already installed in machine
ROOT is part of that configuration. This bundle contains public DER files
for exact read-only comparisons and does not include provisioning requests.

## Prepare and run

1. Extract the ZIP on the host. Run `shasum -a 256 -c SHA256SUMS` from the
   extracted directory. Keep the matching manifest and `desktop/SDK-BUILD.txt`
   with the results. Record the device model, ROM build shown in About,
   and device clock. The report also records the CE version and UTC time
   returned by the device.
2. Copy the complete `ExecutionTrust` directory to the configured path.
   The reference shortcuts target `\WinceTrust\ExecutionTrust`. Use a fresh
   directory and leave `trust-absent.dll` absent. Archive any previous
   reports on the host before replacing an older deployment.
3. Tap **Run All Tests** once. If Windows Mobile displays an execution prompt,
   record its wording and use the same one-time response for comparable
   probes. The runner does not answer prompts. If a probe times out, preserve
   the report. At the end, record the compact summary and copy its
   `TrustResults` run directory to the host. If the ROM prevents the signed
   supervisor itself from opening, record that shell outcome separately.

Each case uses a fresh process. The unsigned and signed EXE probes use
the same linked PE, and the DLL pair uses the same ARMv5TE fixture. The
supervisor is a byte-for-byte copy of the signed EXE under a distinct
filename. The signature uses the existing development identity and
`legacy-ce-sha1` profile.

| Order | Probe |
| --- | --- |
| 1–4 | Unsigned EXE alone, then unsigned EXE loading the missing, unsigned and signed DLLs |
| 5–8 | Signed EXE alone, then signed EXE loading the missing, unsigned and signed DLLs |

The missing DLL control expects a file/module-not-found code (2, 3 or
126). For either existing DLL, a completed observation requires
`WinceSigningMarker` to return `0x57435347`, the missing-export lookup to
fail, and `FreeLibrary` to succeed. The worker reports the actual native
codes, including a zero error value if a failing API did not set last
error. A failed launch, failed load, incorrect marker or DLL cleanup
failure is recorded with its observed stage. A policy rejection may be
a valid ROM outcome even when the probe classifies the operation as an
unexpected failure.

## Reports and interpretation

Each shortcut that records results creates a fresh
`ExecutionTrust\TrustResults\<UTC-seconds>-<tick>-<attempt>` directory.

| File | Contents |
| --- | --- |
| `report.txt` | Readable case status, process and child observations, marker and native errors, and summary |
| `report.json` | Schema-versioned structured result, including case IDs, PIDs, DWORD exit codes, classification, cleanup status, and device state where collected |
| `report.jsonl` | Synced event journal for recovery when the final JSON was never published |
| `*.request`, `*.started`, `*.result` | Per-case worker protocol files retained for diagnosis |

The runner writes and syncs each start before calling the loader. It
requires the expected case record, matching child trust checkpoint, and a
confirmed zero process exit to record an observed probe. After
`CreateProcessW` returns a handle, it waits up to 20 seconds, then requests
termination on a timeout or wait failure and allows up to 3 seconds to
confirm exit. It stops scheduling probes if cleanup cannot be confirmed.
A ROM can show a security prompt during the synchronous launch call.
If that call remains blocked or the device resets, the journal retains the
last start without a terminal result. Report publication depends on the
target volume accepting write and flush requests. A final report marked
`complete` means the run accounted for all its cases. Failed tests can be
part of a complete run.

Before launching the matrix, the supervisor attempts read-only snapshots of
both current-user and local-machine CryptoAPI store names. It probes ROOT,
Normal, Privileged and SPC by their documented names for certificate counts
and exact development CA and leaf DER matches. It also reads the available
RAPI (4097), unsigned-CAB (4101), unsigned-app (4102), unsigned-prompt (4122)
and tier (4123) DWORDs under `HKLM\Security\Policies\Policies`. Missing or
protected values and stores appear as errors or unavailable data. The
registry calls return their own status codes. The CryptoAPI store names
visible on the ROM may differ from the provisioning CSP names.
[Windows Mobile policy settings](https://automation.honeywell.com/content/dam/honeywell-edam/sps/ppr/en-us/public/support/cyber-security-notifications/windows-mobile-6_5-network-security-guide-en.pdf#page=25).

| Evidence | What it establishes |
| --- | --- |
| Host `signature=valid` | The authenticated digest and PKCS#7 signature verified on the host. |
| Host `host_trust=trusted` | The signer chains to the supplied development CA under the host's legacy profile. |
| Readable policy and store values | The observed state through the supervisor's access on this ROM. |
| Successful launch, marker or CAB install | The operation completed under the current ROM state and any operator response. |
| `CeGetCurrentTrust` | The reporting process's raw OEM trust value, where 0 is FALSE, 1 is RUN and 2 is TRUST. The value alone does not identify which rule authorized execution or confer a separate trust reading for a DLL. |

Keep prompt text, choices and any shell messages with the reports. The
runner does not infer a certificate authorization source from execution,
and the same outcome for both variants is a valid observation.

## Run the two manual CAB checks

1. Confirm **Rust WinCE Execution Trust Probe** is absent from Remove
   Programs and `\Program Files\WinceTrustCabProbe` is absent. Tap **Install
   Unsigned CAB** and interact with the stock installer. Select **Device**
   if prompted. Record the exact installer prompt, decision and result.
2. The shortcut launches wceload interactively and waits up to 120 seconds
   once it receives a process handle. It records the installer exit code,
   native errors and file/directory state at the reference path. If it sees a
   fresh installed EXE there after the installer exits, it runs that EXE's
   trust probe and records its separate outcome. A zero installer exit by
   itself is insufficient to confirm installation. If the installer is
   still open when the wait expires, finish or cancel it by hand and use
   **Record CAB State**. The runner leaves the installer open in this case.
3. Uninstall only **Rust WinCE Execution Trust Probe** in **Settings →
   System → Remove Programs**. Tap **Record CAB State** and verify the
   installed file and directory are absent. If the install location was
   redirected or removal was incomplete, record the actual location and
   resolve it before running the next CAB.
4. Repeat with **Install Signed CAB**, including the removal and final
   state snapshot. Keep the separate report directories in order with the
   installer prompt notes. The CABs carry identical installer metadata and
   the same unsigned app, with no setup DLL or autorun. If Windows Mobile
   consumes either CAB, restore its verified bytes from the ZIP.

After collecting the reports, remove only the test application and staging
directory created for this run. Leave the existing device configuration and
certificates in place. [Wceload options](https://docs.advancedinstaller.com/wince-winmobile-wceload.html).

## Rebuild on the host

Run the pinned SDK `tests/sdk.sh check-ce` workflow with an isolated output
directory. From the project root on the signing host, use the existing
`.env` keystore and deployment settings. Supply the existing development
leaf password file through `WINCE_SIGN_PASSWORD_FILE`. The package wrapper
uses Cargo, OpenSSL, osslsigncode, gcab, shasum and Info-ZIP.

```sh
bash tools/package-execution-trust.sh <isolated-check-ce-output> target/wm6-execution-trust
```

The host verifies all signed variants and confirms each signer matches the
bundled public leaf exactly. It also verifies that both CABs extract the
same metadata and application. The executable runs and Windows Mobile CAB
installer behavior still require evidence from the target ROM.

## Reported iPAQ run

The operator subsequently reported that all eight EXE/DLL cases passed on the
physical HP iPAQ 214. Both signed and unsigned EXE processes returned
`OEM_CERTIFY_TRUST`. The source report files and ROM build were unavailable
for independent review. This evidence covers loose EXE and DLL probes.
CAB installation and authorization of a real driver remain separate device
checks.
