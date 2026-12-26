# Native compatibility tests

## Routine batch

Build from the host checkout. Use `make build` first if the SDK image is absent.
Docker runs the pinned Rust tests. The report tool uses Python 3.9+ with only
the standard library. No desktop Rust installation, CERF integration, target
DLL distribution or second test executable is required.

```sh
make test-host
make wince-test
# For shared SDK and toolchain changes build all examples as well
make check-ce
```

1. Keep `target/wince/inspection/manifest.txt` with your host build. Check the
   SHA-256 there against `target/wince/bin/wince-test.exe`. Only use outputs
   after a successful build. Use a short writable path with room for at least
   64 more UTF-16 units and space for the journal and scratch files.
2. Manually copy just the EXE to `\Storage Card\wince-test.exe` on the
   [documented CERF device](emulator.md) or iPAQ. Launch it once in File
   Explorer. The default runs every case in registry order with the supervisor
   self-checks first. No SDK case requires input. The deliberate hang takes
   about two seconds with the default settings.
3. Wait for the final summary. Note its directory and dismiss the dialog.
   The report is `\Storage Card\wt-<eight hex digits>\test-results.jsonl`.
   If installed elsewhere, the run directory is always beside the EXE.
   After cleanly unmounting storage, export that one file unchanged. Use
   distinct host filenames for different runs. Report the profile, ROM,
   storage type and any intervention along with it.
4. Parse the file. The optional baseline must have the same selection filter,
   architecture, reported OS version and profile. Compare the same physical
   platform, ROM, storage and timeout settings. The default profile label
   `unspecified` cannot distinguish devices with the same OS version.

```sh
make report REPORT=results/cerf.jsonl
make report REPORT=results/cerf.jsonl BASELINE=results/previous-cerf.jsonl
python3 -B tests/report.py results/cerf.jsonl --baseline results/previous-cerf.jsonl
```

The Python CLI exits 0 for a complete run without unexpected failures or
regressions, 1 for failures or regressions, and 2 for invalid or incomplete
input. Make propagates unsuccessful commands as build failures. Review skips
even with a zero exit. The tool lists lost passes, newly timed-out cases,
missing IDs and lost cleanup confirmation. It does not update baselines.

### Selection and build identity

For File Explorer launches, build defaults into the same EXE. For example,
use `make wince-test MODULE=runner PROFILE=cerf-pxa270-wm6` for bootstrap
checks, or `make wince-test MODULE=io TIMEOUT_MS=15000` for one module.
Rebuild with no selection to restore the full suite. `PROFILE` describes the
intended deployment, never an automatically detected device. A command line
such as `--module io --timeout-ms 15000` replaces the built-in options.
Modules are the first component of each case ID. The timeout override applies
to each selected case, including intentional hangs. Valid values are
1 through 3,600,000 ms. Normal cases default to 30 seconds with longer limits
for stress cases. The registry declares exceptions.

[The build script](../tests/sdk.sh) copies workspace sources into a fresh
offline container, selects clang-16, builds the workspace CLI, regenerates
the adapted archive inside the container and calls `cargo wince build -p
wince-test --release`. The Make targets embed Git HEAD with a dirty marker,
a SHA-256 over sorted source file digests and build selections, and the
Docker image ID. The executable digest is recorded separately in the host
manifest. A direct Cargo build without these variables reports unknown
identity and can reuse stale image builtins. The SDK remains on Rust/Cargo
1.100.1, the custom ARMv5TE sysroot, strict alignment flags and fat LTO.

## Adding cases

1. Choose a family in [inventory.json](../tests/inventory.json). The 58
   families follow the [audit](audit.md#api-inventory). `implementation`
   describes the current scope and `verification.audit` preserves the old
   S/B/H/A evidence codes. Record new CERF and iPAQ evidence independently,
   including the build, digest, ROM and report reference. A test association
   does not verify every listed method.
2. Register a small operation in [cases.rs](../tests/wince-test/src/cases.rs).
   Use a unique `module.operation.v1` ASCII ID, at most 80 bytes. Preserve
   existing IDs across refactoring and increment the version for incompatible
   expectations. Use `case!("module.operation.v1", my_test())` for a unit
   check or the explicit form `case!("module.operation.v1", 5000, "pass",
   |dir| my_test(dir))` for a custom budget and an SDK I/O result. Link the
   ID from the relevant inventory rows. Host checks validate this mapping.
3. Keep checks headless. Local assertion macros produce `fail` with source
   location. SDK panics and unwraps use the panic reporter. Propagate SDK
   I/O errors with `?` to retain the raw error. A storage case must opt into
   private directory creation in [child.rs](../tests/wince-test/src/child.rs)
   before using `dir`. Use only relative, controlled names below it. Never
   adopt another directory or scavenge old runs.
4. Join workers before returning. Do not start unmanaged processes. Only
   process cases use a bounded, noninteractive `--probe` helper in this EXE.
   A helper exits on its own or is killed and reaped. If confirmation is
   lost, scheduling stops. Run the host checks and rebuild.

Shared checks live beside the interactive examples. Dialog behavior, focus,
scrolling, orientation changes, repeated open/close and resource reclamation
are separate manual checks using the hello and dialog examples.

## Protocol and recovery

The native supervisor uses `wince-sys` directly for executable discovery,
launch, file transport, ticks, wait, termination and status. A named event
guards against recursive supervision if child arguments disappear. It creates
a new directory with collision retries and a single exclusive `CREATE_NEW`
journal. Every UTF-8 object ends in LF. Writes loop on partial progress, reject
impossible byte counts and call `FlushFileBuffers` after every event. The
runner never relies on SDK append, a buffered destructor or a shared writer.

| Schema 1 event | Contents |
| --- | --- |
| `run_start` | Build and revision, profile, platform from `GetVersionExW` or its error, module filter and ordered plan |
| `start` | ID, module, expected outcome, fixture flag, attempt number and budget, synchronized before spawn |
| `finish` | Same key, actual outcome, evidence match, duration, PID, unsigned exit or null, ready and terminal record status, diagnostic, timeout, termination request, cleanup and native errors by phase |
| `run_end` | Reconciled counts for finished cases, SDK passes, expected self-checks, skips and unexpected results |

Each event carries `v`, a contiguous `seq` and `run`. The run token is local
to the directory. Use the build, platform and report together when archiving.
The private command is `--child <run> <attempt> <id>`. The child exclusively
creates `<attempt>.result` in the new run directory. It syncs a versioned ready
line containing the same token, number and ID, then writes one bounded terminal
line and closes it. A single atomic handle transfer serializes normal,
assertion, panic and exception paths. The supervisor reads only after confirmed
termination. Scratch subtrees `s<attempt>` may remain after failures.

| Outcome | Required evidence |
| --- | --- |
| `pass` | Matching complete success record and code 0 with confirmed cleanup |
| `fail` | Explicit assertion or returned test error and code 1 |
| `panic` | Panic marker with location or static text and code 101 |
| `crash` | Unhandled exception callback record and matching exception DWORD |
| `timeout` | Live at deadline after zero-time recheck, followed by confirmed cleanup |
| `skip` | Explicit reason and code 77 |
| `abnormal_exit` | Missing, malformed, mismatched or unexplained result, even at code 0 |
| `infrastructure_error` | Bootstrap, supervision, transport or cleanup failure |

A deadline includes launch time measured by wrapping `GetTickCount`.
`WaitForSingleObject` has a finite remaining budget. If the child is still
live or waiting failed, request `TerminateProcess` with 124 and allow 3 seconds
for a signalled handle, even if termination failed. `terminated` means the
request succeeded. `cleanup` records confirmation separately. A failed
reap overrides the timeout outcome and leaves `timed_out` set. A kill race
cannot become a pass. Errors retain raw DWORDs. Intentional failures, missing
and malformed results, code disagreement, worker panic, unknown ID, hang,
skip and repeated launches are checked separately from SDK passes.

If a write or sync fails, stop and preserve the original bytes. A close error
on the journal itself can only be reported in the final dialog. After a
supervisor interruption, export the latest run directory's JSONL even without
a summary. The parser preserves the verified prefix, stops at the first
malformed or torn record and lists unfinished and missing cases. Host tests
inject interruptions into the real writer and check the exported stream
against the Python parser. `target/wince/host-fixture.jsonl` is simulated.
Check for surviving children before retrying. Keep the old log and use a
fresh launch. A stuck OS call, fault dialog, storage failure, frozen emulator
or supervisor crash needs external intervention. There is no whole-run
watchdog. A successful flush cannot establish power-loss durability.

## Prerequisites and outstanding device evidence

- **A1** The pinned ARM helper used a relaxed early return on comparison
  mismatch, also reached by acquire and sequentially consistent loads lowered
  to CAS with two zero arguments. The patch now brackets the aligned read and
  both CAS returns, and the read-modify-write loop, with the same
  `InterlockedExchange` operation used by `__sync_synchronize`. This assumes
  a full barrier on unrelated cacheable memory and atomic aligned CE
  interlocked operations. Review `target/wince/inspection/*.txt` and the
  actual COREDLL and scheduler on each profile. Neither disassembly nor
  stress tests prove that assumption. No SMP claim.
- **R1 and PROC1** CE headers inline exit through `TerminateProcess` and
  pseudo-handle 66. `process::exit` does no unwinding or automatic flushing.
  The runtime retries if termination returns. Panic diagnostics are best
  effort, avoid allocator and locks, and may be absent on reentry or early
  failure. `SetUnhandledExceptionFilter` is looked up dynamically. Without
  a callable ROM export or a trustworthy matching record, an exception-like
  DWORD alone never establishes a crash. `Child::kill` requests code 1.
  Follow it with `wait_timeout`. Dropping a handle does not stop a process.
- **A2, T1, F1 and F2** Check loader and worker stack alignment, saved
  registers including r9, ARM/Thumb entry, callback ABI, command transport,
  zero and nonzero exits, process slot and handle reuse, timing across
  suspend, full storage, sync and clean remount. Compare vendor headers and
  calling probes. The image headers and import library are only build evidence.

For new builds, run separately on CERF PXA270, Windows Mobile 6 Professional,
Device Emulator 2008 VGA, 128 MB, guest additions off, and HP iPAQ 214 PXA310,
Windows Mobile 6 Classic, CE 5.2. Record ROM versions, CERF revision, storage
and power state. Review every `runner` fixture, failure and skip. Compare
regressions within the same profile.

## Initial build evidence, 2026-12-26

This record applies to the full 84 SDK cases and 14 supervisor fixtures.
The build used a separate local Docker tag `rust-wince-sdk:compat-check`,
with cached upstream layers and newly built CLI and builtins.

| Input or output | Identity |
| --- | --- |
| Source | `0ef84003efc5c78a6f0e9c8e4363a115f148777b59f0317e2f99df76288c55d7-dirty` |
| Build | `489cdbf7e6983c457573f0969cc0842715460a2b7f037618d6ff4c08665603bc` |
| SDK | `sha256:0c8f4f439bdbefbf5cdd84bdbeebcb3efe432ce1f18ee526acf6ec9c343fdbec` |
| Host | Linux AArch64, clang-16, Rust/Cargo 1.100.1, rustc 20ddd0171, LLVM 23.1.5 |
| Runner SHA-256 | `d3ee95020f93dde4398214aa2683e8c3cefa7bb258a6d2964eef9f6f186088c4` |
| PE | 371,200 bytes, ARM little-endian PE32, entry RVA 0x421c8, subsystem 9, COREDLL.dll |

- Host formatting passed. The two patch tests, seven portable SDK tests,
  nine protocol tests, four simulated supervisor tests and eight Python
  tests passed. The macro crate still has no tests. The Python suite consumes
  the simulated supervisor's journal. The interrupted-write checks run on
  the host to avoid deliberately damaging the exported device journal.
- All 12 examples and the runner linked in a clean container. Their PE
  entries matched the unstripped entry symbols and all 13 copied hashes
  matched the build manifest. The existing unstable `+strict-align`
  warning persists. The ARM assembly text scan found no selected newer
  exclusive/barrier operations, Linux syscall mnemonics, TLS references
  or literal Linux atomic helper addresses. This scan has limited coverage.
- The runner calls the word CAS helper with zero/zero for loads. In the
  rebuilt helper the entry exchange is at 0x24, load at 0x28, interlocked CAS
  at 0x40, success exchange at 0x5c and mismatch exchange at 0x80. The byte
  and halfword helpers also have three exchange relocations each. The release
  store helper brackets its retry loop and the fence uses a stack word.
  Only the two interlocked imports are undefined in the archive.
- Clang ARM layout probes against the image headers agreed with the Rust
  assertions for PROCESS_INFORMATION, OSVERSIONINFOW and EXCEPTION_POINTERS
  and the exception code prefix. The entry saves nine words including r9
  and reserves 84 bytes, preserving incoming 8-byte alignment. This does
  not establish the loader's initial alignment or vendor ABI.
- No device, virtual card or ROM was used in these build checks. The native
  runs are recorded below.

## First CERF run, `0345a8ef`

The original export was recorded at `target/wince/bin/wt-0345a8ef/`. Its
JSONL SHA-256 was
`164876e964db3d53cf22f4a6cb6e80bae8587efd73ff833e260276fd1d3e4f5d`.
The run selected the full suite on the CERF profile documented in
[Emulator Setup](emulator.md).
The journal reports CE `5.2.1235`, platform `3` and profile `unspecified`.
The exact CERF source revision and ROM image digest were not captured in the
run record.

| Input or output | Identity |
| --- | --- |
| Source | `0ef84003efc5c78a6f0e9c8e4363a115f148777b59f0317e2f99df76288c55d7-dirty` |
| Build | `489cdbf7e6983c457573f0969cc0842715460a2b7f037618d6ff4c08665603bc` |
| SDK | `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9` |
| Compiler | Rust 1.100.1, rustc `20ddd0171`, ARMv5TE target |
| Runner SHA-256 | `a7f361c1e61c4f37767847bb87095164d4c6931c2fd59f8737bbc9168045fbac` (matching local build manifest) |

`make report REPORT=target/wince/bin/wt-0345a8ef/test-results.jsonl`
recovered all 193 journal events and reported an interrupted run (analyzer
exit 2, no `run_end`). All 14 supervisor fixtures matched, including the
intentional skip. Of 84 planned SDK cases, 78 passed, four finished with OS
error 18 and two never started. There were no SDK skips.

| Case | Outcome | Diagnostic | Supervisor cleanup |
| --- | --- | --- | --- |
| `fs.metadata.v1` | `infrastructure_error` | Scratch cleanup | Confirmed |
| `fs.enumerate.v1` | `fail` | `Other (os error 18)` | Confirmed |
| `fs.nested.v1` | `infrastructure_error` | Scratch cleanup | Confirmed |
| `process.invalid.v1` | `infrastructure_error` | Scratch cleanup | Unconfirmed |
| `process.spawn.v1`, `process.kill.v1` | Missing | Scheduling stopped after `process.invalid.v1` | Never started |

The export contains four empty scratch directories (`s37`, `s40`, `s41`,
`s96`). The journal's cleanup field records process and handle confirmation.
The scratch cleanup diagnostic came from the child. For the process module,
the infrastructure-error terminal record lacked the normal completion
evidence the supervisor requires before scheduling another case.

On the tested volume, the initial `FindFirstFileW` wildcard search in an
empty directory returned `ERROR_NO_MORE_FILES`. `read_dir` previously
recognized only `ERROR_FILE_NOT_FOUND` at that stage, so recursive removal
returned before reaching `RemoveDirectoryW`. The fix recognizes both
no-match codes after the directory attribute check. Missing paths, ordinary
files and other native failures return errors. `FindNextFileW` uses error 18
for exhaustion after a search starts. Exact-path metadata uses it for
`NotFound`. See [FindFirstFile for Windows CE 5.0](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms889678(v=msdn.10))
and [FindNextFile for Windows CE 5.0](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms889873(v=msdn.10)).

The new `fs.empty_tree.v1` and `fs.enumerate_errors.v1` cases cover repeated
exhaustion of an empty iterator, removal of an empty root and nested empty
leaves, missing and non-directory inputs, and preservation of a file passed
to recursive directory removal.

### Corrected build verification

- `make test-host` passed formatting, 22 Rust tests and 8 Python tests.
  The first formatting check failed on the new case registration and passed
  after applying the pinned formatter's layout. The macro crate has zero
  tests. The new filesystem cases require CE.
- `make wince-test` and the isolated `check-ce` build linked the runner and
  all 12 examples using the same source revision, image and compiler listed
  above. The existing unstable `strict-align` warning was emitted. The
  corrected build ID is
  `a97558d4bdff5f581b291a8de768e48b33deb483ad5ac2229bd548e6f53af41f`.
  The runner is a 380,928-byte ARM CE PE32 with entry RVA `0x44478`, subsystem
  9 and COREDLL imports for directory attributes, search and removal. Its
  SHA-256 is `21a955bddbd4566354418517f9358fbcc74bc9b41ef15546e628d5229434e043`.
  The run builds produced matching runner hashes. The ARM assembly and SDK
  headers agreed on a 560-byte search record. The emitted calls check the
  native failure sentinels before reading last error, and the search handle
  is released through `FindClose`.

## Verified native runs

`make report REPORT=...` exited 0 for each export. Both journals contain
202 events with a valid `run_end` and the same 100 planned case IDs. Each
recorded 86 SDK passes, 14 matching supervisor fixtures, confirmed cleanup
for all 100 outcomes, zero unexpected failures and zero SDK skips. The
fixtures included one expected skip and one intentional hang that timed out
and was reaped with exit code 124.

| Profile | Reported OS | Report path | Journal SHA-256 |
| --- | --- | --- | --- |
| Physical HP iPAQ 214, PXA310, Windows Mobile 6 Classic | CE 5.2.1711, platform 3 | `target/wince/bin/wt-0009b005/test-results.jsonl` | `c20fc5ef44125cd38af384d90ebc29ae797a40bdce8f99b4804b790110a053e3` |
| CERF, PXA270, Windows Mobile 6 Professional | CE 5.2.1235, platform 3 | `target/wince/bin/wt-0350c237/test-results.jsonl` | `0079243084ade72fcb59498554939065ee7babc1bb00a3d8e1f1f40a589c21a3` |

Both journals identify the corrected ARMv5TE build
`a97558d4bdff5f581b291a8de768e48b33deb483ad5ac2229bd548e6f53af41f`,
the source revision and SDK image listed under the first CERF run, and
Rust 1.100.1. The local PE matches the corrected build manifest's SHA-256
`21a955bddbd4566354418517f9358fbcc74bc9b41ef15546e628d5229434e043`.
Recomputing the build ID from the current source and recorded selections
also matched both journals. The journals carry the build ID. The executable
digest comes from the host artifact and manifest. Both journals use
`profile=unspecified`. The device
labels come from the run context. Exact ROM digests, CERF revision, storage
configuration and power state were not recorded in the journals.

The four error-18 cases from the first CERF run passed on both profiles.
Both new filesystem regressions and the previously unstarted
`process.spawn.v1` and `process.kill.v1` also passed on both. The results
exercise the registered atomic, synchronization, thread, timing and I/O
scenarios under the conditions of these two runs. ARM memory ordering,
full vendor ABI conformance, arbitrary scheduling and resource exhaustion,
suspend behavior, and power-loss durability still require separate evidence.
The native suite has no deliberate exception/crash fixture. See the
[audit follow-up](audit.md#native-verification-follow-up).
