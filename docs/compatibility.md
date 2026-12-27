# Native compatibility tests

See the [Stage 3.5 verified native runs](#stage-35-verified-native-runs).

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

1. Choose a family in [inventory.json](../tests/inventory.json). The 59
   families follow the [audit](audit.md#api-inventory). `implementation`
   describes the current scope and `verification.audit` preserves the old
   S/B/H/A evidence codes. Record new CERF and iPAQ evidence independently,
   including the build, digest, reported OS version and report reference. A
   `matched` entry covers the family’s linked case IDs and fixture
   expectations. Other methods and inputs remain outside the recorded evidence.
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
| `finish` | Same key, actual outcome, evidence match, duration, PID, unsigned exit or null, ready and terminal record status, diagnostic, timeout, termination request, cleanup and native errors by phase. A pass can carry a capability note in its diagnostic. |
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
Rust 1.100.1. The baseline PE matched the corrected build manifest's SHA-256
`21a955bddbd4566354418517f9358fbcc74bc9b41ef15546e628d5229434e043`.
Recomputing the build ID from the baseline source and recorded selections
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

## Stage 3.1 I/O, files and paths

The first Stage 3.1 build included **101 SDK cases and 14 supervisor fixtures**.
All previous IDs are retained. The 100-case reports above describe the earlier
build only. A complete unfiltered run of that build produces 232 events.
Use the routine manual procedure above and compare each export against the
previous journal from the same device. Keep the two original run directories.

| New cases | What they exercise |
| --- | --- |
| `io.cursor`, `io.adapters`, `io.streams` | Fixed and growable buffers, seek bounds, empty reads, interrupted bytes, chain and take, delimiter handling, relative seek after buffer bypass |
| `io.vectored`, `io.line_writer`, `io.recovery` | Slice advancement, scalar fallback, line delivery, formatting errors, partial flush, retry and disassembly |
| `ffi.os_strings`, `path.components`, `path.edit` | Unpaired surrogates, split pairs, mixed separators, double-ended iteration, prefix boundaries, ancestors and editing |
| `fs.resize`, `fs.duplicate`, `fs.options` | Exclusive creation, seek restoration on resize and failure, shared position, handle lifetime, sharing flags and append after rewind |
| `fs.times`, `fs.permissions`, `fs.literals` | Handle and path timestamps, read-only changes, literal path validation, supplementary characters, recursive construction and guarded cleanup |

IDs in this table all end in `.v1`. The first nine checks also run against
SDK sources on the host. The last six require CE and use the existing private
scratch directory protocol. Record raw file errors and the volume type. In
particular, exclusive sharing and timestamp updates can vary by
driver. The checks propagate errors rather than silently accepting missing
functionality.

### Application contract

- Import `wince::io::prelude::*` for the four stream traits. Use
  `Read::by_ref` or `Write::by_ref` on duplex streams. Vectored defaults
  use the first nonempty buffer, or an empty buffer if all are empty.
  Slice views have no promised native ABI. Bound `repeat` with `take`.
  Unbounded direct reads to end or string return `OutOfMemory`.
- `LineWriter` sends complete LF-terminated lines to the underlying writer.
  Call `flush` to drain a partial line. Writer `into_inner` drains pending
  bytes and returns the writer inside `IntoInnerError` on failure.
  `BufWriter::into_parts` does no I/O. Drop is best effort. CE panics still
  terminate the process. Panic recovery is exercised only with host unwinding.
- `OsString::from_wide` and `OsStr::encode_wide` are inherent methods.
  WTF-8 storage allows borrowed UTF-8 and preserves arbitrary UTF-16 units.
  Use `to_str` or `into_os_string().into_string()` for checked text.
  Legacy `Path::as_str` and `PathBuf::into_string` require Unicode and panic
  otherwise. `file_name`, `file_stem` and `extension` retain their UTF-8
  signatures. Their `_os` counterparts preserve native names.
  `DirEntry::file_name` now returns `OsString` in place of `String`. Call
  `into_string()` for a checked conversion or `to_string_lossy()` for
  display. `Path::new` accepts `AsRef<OsStr>`. Generic callers that
  previously bounded inputs only by `AsRef<str>` can pass the resulting
  `&str`. Program names passed to `Command` remain Unicode.
- Equality and hashing preserve spelling. Component operations normalize both
  separators and skip interior dots without resolving parents. A final dot
  component still has no file name. Pushing an empty path can add a trailing
  separator to an existing path. There is one CE root and no drive or UNC
  model. Native paths use backslashes and allow at most 259 UTF-16 units,
  including any search suffix. NUL, wildcards and empty literals are rejected
  except that recursive creation of an empty path is a no-op. Root metadata,
  relative names and trailing separators use native volume behavior.
  Recursive removal rejects roots and parent traversal. Use a private tree
  without concurrent replacement. Partial changes survive failures.
- `File::try_clone` shares ownership of the original handle and its seek position.
  The final owner closes the handle. All owners retain the same sharing mode.
  The method keeps its `io::Result<File>` signature and currently requires
  neither a native duplication call nor a new allocation. `File` remains
  single-threaded, without the desktop `std::fs::File` Send and Sync traits.
  Serialize access during `set_len`, which seeks, resizes and restores the
  original position. The volume controls extension contents. Appending still
  seeks before each write. Use one writer and request `share_mode(0)` when
  exclusivity is needed. Flush user buffers first. Both sync methods call
  FlushFileBuffers. Power-loss durability is unverified.
- Permissions expose only the read-only attribute through a path-based
  read-modify-write. No handle-based attribute setter, ACLs, canonicalization,
  links or locking are provided. Zero FILETIME values report `Unsupported`.
  Setters truncate to 100 ns and reject zero, all-ones and overflow. Volumes
  may have coarser precision. The path setter opens an existing writable file.

### Stage 3.1 build evidence

- Source `6efeec602f8b7d206113594544ea8c52319a73d6021ec5929c84dab017deff54-dirty`,
  Rust 1.100.1 (`20ddd0171`), Cargo 1.100.1 (`3acc79c0c`), SDK image
  `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`.
  Unfiltered build ID
  `8b58f6561ab04f367dcfaaea7573dfc1f3606471c9e5282fbe98760c85f7e774`.
- `make test-host` passed pinned formatting, 37 Rust tests (35 runner,
  2 CLI, 0 macro) and 8 Python tests. Host-only cases include every UTF-16
  code unit, comparisons with host path iteration, invalid extensions,
  native length limits, FILETIME conversion and panic recovery.
- `make check-ce` linked all 12 examples and the runner. `make wince-test`
  independently produced the same 450,048-byte ARM CE PE, subsystem 9,
  entry RVA `0x51660`, SHA-256
  `43b5bb92daeed77036910322ca827f36e6b011f5f0cf08491812cdf664d43398`.
  The existing unstable strict-align warning remains.
- SDK headers, libcoredll.a and final COREDLL imports agree on DuplicateHandle,
  GetFileInformationByHandle, SetEndOfFile, SetFileAttributesW and SetFileTime.
  A first 52-byte C layout assumption failed. CE adds dwOID at offset 52.
  The corrected clang-16 ARM probe with short wchar and _WIN32_WCE=0x502
  and Rust assertions agree on 56 bytes, alignment 4 and field offsets.
  ARM code zeroes 56 bytes. The duplication call matches the C probe with
  process pseudo-handles 66, aligned stack and trailing arguments 0, 0, 2.
  These checks do not establish ROM export availability or vendor ABI parity.
- The CERF run of this earlier build is recorded below. The successful iPAQ
  journal uses the corrected build.

### Stage 3.1 CERF failures and follow-up

CERF CE 5.2.1235, platform 3, completed all 115 cases in
`target/wince/bin/wt-03eda934/test-results.jsonl`. Its SHA-256 is
`41432c9fe582586a481f4823f585978f58372988272e483c4f88cec37445aac4`.
The parser reported 97 SDK passes, 14 matching supervisor fixtures, four
unexpected outcomes, zero skips and confirmed cleanup for all cases.

| Case | Observed outcome |
| --- | --- |
| `fs.enumerate.v1`, `fs.literals.v1` | Ready record present, terminal record missing, exception exit `0xc0000005` |
| `fs.duplicate.v1` | `InvalidInput`, native error 87 |
| `fs.times.v1` | Handle timestamp check passed. The path modified-time assertion failed. |

The old PE imported `memcpy`. The CERF log gives return address
`0x00070708` for repeated faults at `coredll.dll+0x53d04`, including
the fault at `0x1c00000c`. In the matching linked executable,
`0x00070704` calls `memcpy` inside the byte-vector clone used by directory
entries. The log does not identify which case produced a particular abort.
The caller uses `orr` to form stack addresses before copying the returned
entry. These instructions rely on the Rust ARM stack being 8-byte aligned.

The failed timestamp was `0x156ea17800000000` seconds. The expected value
was `0x00000003156ea178` seconds. The old timestamp caller used
`orr r5, r0, #4` on a stack slot to advance one word. If SP enters Rust
four bytes off an 8-byte boundary, that OR leaves the address unchanged
and the caller reads the seconds one word early. The recorded values
match that error exactly. The same incoming misalignment would shift
the directory entry copy and corrupt its owned-vector fields. The
original PE entry preserved the incoming stack alignment without correcting
it. This diagnosis follows the emitted instructions and observed values.
The journal did not record the incoming SP.

The ARM entry now saves the incoming stack, aligns it to 8 bytes, calls
the Rust body and restores the original stack on return. Incoming thread
and window callbacks still need their own ABI measurements. The CE layout
probe confirmed the 560-byte search record, filename at byte 40,
56-byte handle metadata record and 8-byte FILETIME with low word first.
The find and time signatures matched the SDK headers and import library.
The enumeration buffer is initialized before each synchronous call.
The entry owns its decoded bytes and the iterator closes the independent
search handle with FindClose. This review found no change required in
UTF-16 ownership or FILETIME arithmetic. See the [CE search record
reference](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms892378(v=msdn.10)).

The archive contains DuplicateHandle, but CERF rejected the file-handle
operation. The SDK now uses reference-counted ownership of the original
open file. Clones retain the same cursor and share restrictions, survive
either wrapper being dropped, and close the handle once on final drop.
The runner no longer imports DuplicateHandle. This behavior applies to
SDK File values within the process.

The rebuilt plan contains **102 SDK cases and 14 supervisor fixtures**.
It keeps all 115 previous case IDs and adds `intrinsics.stack_alignment.v1`.
The existing filesystem tests also check clone lifetime under exclusive
sharing, timestamp agreement across path and handle queries, and ownership
of multiple directory records after closing the search. A complete run
should produce 234 events.

Pinned formatting, 37 Rust host tests and 8 Python tests passed.
`make check-ce` built all 12 examples and the complete runner in a fresh
container. The inspection directory includes entry disassembly and PE
headers. The runner is ARM CE PE32, subsystem 9, with entry RVA `0x1000`.
The existing strict-align warning remains.

| Build input or output | Identity |
| --- | --- |
| Source | `6efeec602f8b7d206113594544ea8c52319a73d6021ec5929c84dab017deff54-dirty` |
| Runner build | `95da61e8962cc56b0d5c8c1f9b280cfa4dddda92440a08ef99d3dc0dddfa0492` |
| SDK image | `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9` |
| Rust and Cargo | 1.100.1, rustc `20ddd0171`, cargo `3acc79c0c` |
| Runner SHA-256 | `f048e5d93a0ce8448f37a7838d712a8947c98e5608e518f8b240abcea3441bc7` |

### Stage 3.1 verified native runs

Both journals passed `make report` and contain 234 events with a valid
`run_end`. Their ordered plans match all 116 registered case IDs. Each run
recorded **102 SDK passes, 14 matching supervisor self-tests, zero unexpected
failures and zero SDK skips**. Every finish record confirmed cleanup. The
intentional skip counted as a matching supervisor fixture. The intentional
hang was terminated and reaped. Both export directories contain only the
journal.

| Profile | Reported OS | Report path | Journal SHA-256 |
| --- | --- | --- | --- |
| CERF, PXA270, Windows Mobile 6 Professional | CE 5.2.1235, platform 3 | `target/wince/bin/wt-040606d4/test-results.jsonl` | `bc51eb2b008561338f73cab796d446a1c2d6d085b234ec32bb47126ca4aba54b` |
| Physical HP iPAQ 214, PXA310, Windows Mobile 6 Classic | CE 5.2.1711, platform 3 | `target/wince/bin/wt-000c0096/test-results.jsonl` | `fcd4505fe3b31d3a73acf6dcd832aed31a7e759956c16a3db406202ca56f5f6f` |

Both journals report the corrected build ID, dirty source revision, SDK image,
Rust 1.100.1, and ARMv5TE. Those fields agree with the build manifest.
Recomputing the build ID from the source files and unfiltered selection also
matched. The local PE digest matches the manifest. The journals carry the
embedded build ID, and the host artifact supplies the executable digest.
Both journals label the profile `unspecified`. Device identities come from
the run context and agree with the reported CE build numbers. Exact ROM
digests, CERF revision, storage configuration and power state were unrecorded.

The analyzer reported no regressions against the earlier CERF failure
journal and the earlier iPAQ baseline. All four earlier CERF failures
passed in the corrected CERF journal. The historical journals and crash
evidence remain available.

| Area | Observed on both profiles |
| --- | --- |
| I/O | Registered cursor, adapters, vectored fallback, formatting, line buffering and writer recovery scenarios passed. |
| OS strings and paths | UTF-16 round trips including unpaired surrogates in memory, path iteration and editing, and enumeration of Unicode disk names passed. Acceptance of unpaired surrogates as on-disk filenames remains unverified. |
| Filesystem | Enumeration, literal name handling, directory records after search closure, resizing, permissions and path/handle timestamp queries passed. |
| Shared file ownership | The clone shared the file position, survived dropping the original wrapper, and kept the file exclusively open until final drop. The test then reopened and removed the file. |
| ARM process entry | `intrinsics.stack_alignment.v1` observed an 8-byte-aligned stack inside the Rust case. The archived PE disassembly shows the thunk aligning SP before the Rust call and restoring it on return. |

The successful runs establish behavior for the tested cases on the two
reference profiles. The earlier alignment diagnosis remains an inference
from the failing values, crash location and emitted instructions. Neither
journal measured the loader’s incoming SP before the thunk or identifies
which earlier case generated a particular crash dialog. Formal ARM ABI
and memory-ordering guarantees, callback entry alignment, concurrent append,
power-loss durability, storage exhaustion and results on other ROMs or
filesystems still require separate evidence.

## Stage 3.2 threads, synchronization and TLS

The unfiltered runner retains the 116 Stage 3.1 IDs and adds 12 SDK cases
in `thread`, `mutex`, `once`, `barrier`, `lazy` and `tls`. Expect **114 SDK
cases and 14 supervisor self-tests**. New cases use the normal 30 s child
budget. The supervisor, protocol and archived results are unchanged.
`previously_matched` in the inventory identifies older cases that matched
on both profiles before a family gained pending cases.

### Thread and ownership contract

- `thread::current()` and both handle types expose the same cloneable
  `Thread`. Its opaque ID is unique within this process. Exhaustion panics
  before reuse. Names are Rust metadata. `Builder::spawn` and
  `spawn_scoped` reject embedded NUL with `InvalidInput`. Zero stack size
  selects the PE default. Nonzero sizes request a reservation with the
  header flag `STACK_SIZE_PARAM_IS_A_RESERVATION` (0x10000). Requests must
  leave room for rounding up to 64 KiB in a DWORD. The ROM can reject the
  call. A successful launch does not establish the actual reservation.
- Creation transfers a boxed closure and packet reference to one callback.
  On failure the caller saves the OS error before reclaiming both. A
  `OnceLock<Mutex<T>>` publishes a Send-only result without exposing a
  shared reference to it. `is_finished` polls the native handle with zero
  timeout and panics on wait failure. `join` waits through TLS cleanup and
  returns `io::Result<T>`. Ordinary drop closes the handle and detaches.
  Close errors during drop cannot be returned. Panic terminates the whole
  process. There is no unwind, panic payload or cancellation.
- `scope` uses an invariant, higher-ranked lifetime. A participant registers
  each successful spawn before it can return. The scope owns the native
  handles independently of the typed handles and waits outside the list
  lock so workers can register nested spawns. Explicit joins can remove a
  confirmed handle early. Even a forgotten handle cannot bypass the wait,
  though forgetting it leaks its Rust packet. Failure to confirm exit while
  draining aborts before borrowed storage can expire. A blocked worker or
  cyclic join can block the application indefinitely.
- `unpark` publishes under the token mutex. Repeated calls coalesce.
  `park` and `park_timeout` consume at most one token. A timeout racing a
  notification either consumes it while holding the mutex or leaves it for
  the next call. Timed waits depend on the existing performance counter.
  Native failures in these infallible APIs panic.

### TLS lifecycle

`wince::thread_local!` creates static `thread::LocalKey<T>` values. Both
ordinary and const expressions initialize lazily. Values can be non-Send.
`with` and `try_with` lend only for the callback. Cell and RefCell helpers
include `set` (bypasses first initialization), `replace` and `take`, plus
Cell `get` and `update` and RefCell `with_borrow` and `with_borrow_mut`.

One process-lifetime CE index holds a per-thread registry. In the SDK
headers preprocessed for ARM and CE 5.2, `kfuncs.h` implements `TlsAlloc`
as `TlsCall(0, 0)`. `winbase.h` defines failure as DWORD 0xffffffff and
declares pointer-returning `TlsGetValue` and BOOL `TlsSetValue`. The three
callable symbols and `CreateThread` were checked in `libcoredll.a`. No
index is recycled while another thread may hold state. Index exhaustion
is cached and fails subsequent spawns. Worker slot installation or
unlink failure panics. Access to an unavailable slot fails via `try_with`.

A pending entry blocks same-key recursion. Other keys can initialize
without an outstanding registry borrow. Normal SDK worker return disables
all keys before dropping values on that worker. During teardown and
recursive initialization `try_with` returns `AccessError`, and `with`
panics. `current()` remains usable during destruction. Destructor order
is unspecified. Main and foreign threads have no SDK worker return hook
and retain allocations until process exit. Avoid TLS on short-lived
foreign threads. Forced termination, panic and direct exit skip cleanup.
Do not depend on TLS for flushing or releasing essential resources.

### Synchronization review

- Mutex, RwLock, Condvar and Barrier support const construction. First use
  lazily initializes boxed critical sections, so a try operation can wait
  for initialization. Lock acquisition, extraction and condition waits
  retain SDK I/O results. No poison survives process abort. Poison queries
  are false and clearing has no effect. Guards stay on their owning thread.
  `RwLockWriteGuard::downgrade` transfers ownership under the state mutex.
  Writer preference remains, including the recursive-read deadlock risk.
- Barrier waiters recheck the generation and elect one leader per round.
  `Once::wait`, `wait_force`, `call_once_force`, `OnceLock::wait` and
  `LazyLock` use the existing acquire/release state machine. Only the
  winning initializer can take the lazy closure. Recursive initialization
  can deadlock. Contention uses millisecond polling.
- Condvar registration precedes guard release. Queue removal after a
  successful signal wins over a concurrent timeout before cleanup.
  Notifications are transient. Use predicate loops. Notification can
  fail partway through a broadcast and wait errors can consume the guard.
- The existing MPSC APIs cover the pinned stable channel operations.
  Receiver remains single-consumer. Native resource failures may panic
  even during drop. The existing `recv_deadline` is an SDK extension.
  Rust 1.100.1 marks it and `is_disconnected` unstable and hides
  `send_timeout` for internal tests. No channel algorithm changed.

### Stage 3.2 verification

- Host checks passed with pinned formatting, 42 Rust tests (2 cargo-wince
  and 40 wince-test), 8 Python tests and a positive type control plus 7
  expected compiler rejections. Fixtures simulate CE TLS and failed thread
  creation, including last-error capture before closure destruction.
  Initial checks exposed a TLS result alias conflict and a missing fixture
  close symbol. The first runner compile rejected moving a borrowed lazy
  test counter. All three were corrected before the successful checks.
- `make check-ce` built all 12 examples and the full runner in a fresh
  offline SDK. Revision `c591cb76eb49c7cc0140351feb7235530e27fd081293a0a27d572cde463203a3-dirty`,
  source/build ID `6b760ae826b27a3df4026aa11998485ebdb314d703518e36671b6888cf23b301`,
  image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`,
  rustc 1.100.1 (20ddd0171), Cargo 1.100.1 (3acc79c0c), LLVM 23.1.5.
  The pinned strict-align warning persists. The 528,384-byte runner has
  SHA-256 `a97a568c5bd2d4b84fbf5144a0f3beb2517c7f607c74beec285bc5e8a15c51a1`.
- ARM machine 0x1c0, subsystem 9, image base 0x10000, entry RVA 0x1520.
  COREDLL is the only DLL, including the three TLS imports, CreateThread,
  events, critical sections and both interlocked helpers. No PE TLS
  directory. The stripped image contains 42 matching alignment sequences
  for entry and 41 workers. The linked stack probe at 0x111c0 saves r4
  and LR, aligns SP down to eight, calls 0x1d668 with r0 intact, restores
  SP and registers and returns with BX LR. The thunk leaves r9 alone.
  The sampled Rust prologue reserves 24 plus 32 bytes. Assembly scans
  found no Linux TLS helpers, syscall instructions, ARM exclusives or
  literal Linux helper addresses. The CAS helper retains exchange fences
  before comparison and on success and mismatch.
### Stage 3.2 verified native runs

| Profile | Reported OS | Run | Journal SHA-256 |
| --- | --- | --- | --- |
| CERF, PXA270, Windows Mobile 6 Professional | CE 5.2.1235, platform 3 | `043391e6` | `76f9cdadd8743792894b37593a22e695541db34b62f1dff2469e0b7a1a7cd999` |
| Physical HP iPAQ 214, PXA310, Windows Mobile 6 Classic | CE 5.2.1711, platform 3 | `000e3427` | `6fe97e4d278336ca0fbcac6713443490304f167a93d43f3df6881ecf90815fb3` |

The journals are under `target/wince/bin/wt-<run>/test-results.jsonl`.
Both match the revision, build ID, SDK image, compiler version, architecture
and unfiltered 128-case plan for the build above. Both embed the profile
label `unspecified`. Device attribution follows the supplied run mapping
and the matching reported OS builds. The local executable and the copy
on the mounted iPAQ card match the manifest SHA-256.

The report analyzer found 114 SDK passes, 14 matching supervisor
self-tests, zero unexpected failures and zero SDK skips per run. Each
journal has 128 confirmed cleanups and a complete run-end record.
Comparison with the corresponding Stage 3.1 journal found no regressions.
The expected supervisor skip fixture matched on both runs.

| Area | Observed on both profiles |
| --- | --- |
| Thread lifecycle and parking | Stable IDs, name propagation, status polling, join, detach, builder input rejection, token coalescing and timed unpark races passed. |
| Worker ABI | A worker launched with a 256 KiB stack request and observed an eight-byte-aligned Rust stack. The case measures alignment, while actual reservation size remains unmeasured. |
| Scoped workers | Nested borrowing, explicit join, and scope exit after dropping or forgetting handles passed. |
| Synchronization | Barrier generations, leader election, concurrent lazy initialization, Once and OnceLock publication, lock extraction and RwLock downgrade passed alongside existing contention, condition variable, channel and atomic cases. |
| TLS | Per-thread initialization and isolation, recursion rejection, set without initialization, and destructor execution before join returned passed. During teardown, key access failed while thread metadata was still available. |

These cases exercise the documented contracts on two ROMs. Formal ARM
memory ordering, full ABI and interworking, and resource exhaustion
remain open. The TLS lifecycle limits above still apply to main and
foreign threads and forced termination.

## Stage 3.3 collections, environment and processes

The full registry now contains **121 SDK cases and 14 supervisor self-tests**.
Five new `collections` cases cover collisions and growth, entries, destruction,
set operations and hashing. `env.os.v1` checks the OS-string snapshots.
`process.wide.v1` launches two successive bounded helpers, checks a negative
exit code and repeated status, and explicitly closes each handle. A failed
reap or close is an infrastructure error. The supervisor still uses its
independent native bootstrap. Only the quoted `"--probe" "wide" ` prefix
dispatches a potentially ill-formed UTF-16 tail to the headless probe.
Normal child tokens and supervisor options still require Unicode.

### Collection contracts

`wince::collections` re-exports the alloc trees, heap, linked list, deque,
their modules and `TryReserveError`. The SDK hash table uses separate chains
of indices, one cached machine-word hash per entry and dense key/value
storage. Resizing reuses hashes. Removal can move the last entry. Never rely
on iteration order. Equal borrowed and owned keys must have matching hashes.
Lookup is expected constant time and linear under a full collision.
Reservation counts additional elements. Dropping a partial drain removes
all remaining entries and retains allocation.

Both collections support borrowed lookup, entries, custom builders,
iteration, collection from iterators, retention and capacity management.
Set entries follow the experimental 1.100.1 API as an SDK extension with
the hasher omitted from entry types. This subset omits allocator parameters,
`extract_if`, disjoint mutable lookup and set operators. Use the named set
operations. The implementation uses core and alloc directly with no copied
standard library source or additional Cargo dependencies.

`wince::hash::DefaultHasher` wraps core's stable but deprecated keyed
SipHash-2-4 implementation. Direct construction has fixed keys. Hash output
is version-dependent. `RandomState` is also available under
`collections::hash_map`. Each new state attempts to acquire a default
`PROV_RSA_FULL` context with `CRYPT_VERIFYCONTEXT`, generate 16 bytes, and
release the context. Clones reuse the same keys. All three functions are
resolved before acquisition from the borrowed COREDLL module. The SDK
headers and import archive agree on `CryptAcquireContextW`, `CryptGenRandom`
and `CryptReleaseContext`. The archive also lists `CeGenRandom` without a
matching declaration in the inspected headers.

**Default hashing can be predictable.** Missing exports or failed acquisition,
generation or release select a process-local wrapping 32-bit counter for
`RandomState::new`. This fallback provides no security against adversarial
keys. To reject fallback, use `RandomState::try_new()` and handle `None`
before calling `HashMap::with_hasher` or `HashSet::with_hasher`. A successful
provider call alone cannot establish entropy quality. The hashing case
checks consistency regardless of provider availability. Host fixtures
inject provider failures and check cleanup. No general random byte service
is exposed.

### Environment and process contracts

- `args_os()` and `args()` return fallible, owned, double-ended snapshots.
  CE supplies the command tail, so argv[0] comes from `current_exe()`.
  `raw_command_line_os()` preserves the tail. String variants eagerly return
  `InvalidData` for unpaired surrogates. `current_exe()` and `temp_dir()`
  remain fallible, check MAX_PATH lengths and terminators, and retain lone
  surrogates. Use `as_os_str()` or `into_os_string()` for native names.
- `Command` accepts `AsRef<OsStr>` for program and arguments. Inspect them
  through `get_program()` and `get_args()`. Spawn rejects empty programs and
  embedded NULs. The program goes to CreateProcessW separately. Each argument
  is quoted, with twice the backslashes at the end and twice plus one before
  a literal quote. Applications using other command parsers may differ.
- The primary thread handle is closed immediately. A failure is saved so
  the caller can still supervise the process. `Child::close(self)` detaches
  and reports a process close failure first, otherwise any saved thread
  close failure. Drop makes one best-effort close without terminating.
  `Command::status` waits indefinitely and checks close on success. Use
  `spawn`, `wait_timeout`, `kill` and a second finite wait for bounded
  supervision. A successful kill request alone does not confirm death.
  Status is cached only after a signaled wait and successful exit query.
  `code()` interprets the DWORD as signed and `into_raw()` preserves all bits.
- The inspected COREDLL archive lacks `GetEnvironmentVariableW`,
  `GetCurrentDirectoryW`, `GetStdHandle` and `CreatePipe` despite generic
  winbase.h declarations. `GetStdioPathW` and `SetStdioPathW` symbols alone
  establish neither isolated inheritance nor safe concurrent redirection.
  CreateProcessW keeps inheritance disabled and environment, directory and
  startup pointers null. Environment mutation, working directories, Stdio,
  anonymous pipes and output capture remain unsupported. No capture or
  deadlock test applies. The SDK does not read the fixed kernel data address
  used by the header inline for GetCurrentProcessId.

### Stage 3.3 verification

- Source `e244a20de9ac49753f004d4639306d2337250967a8a92811ed482e5eb7be588d-dirty`
  with build ID `5a81c1b5f9f45375bf0fab058c1fc9bf6426eaa97d73b985a6c98fd3783a17fc`.
  SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`,
  rustc 1.100.1 (20ddd0171), Cargo 1.100.1 (3acc79c0c), LLVM 23.1.5.
- `make test-host` passed formatting, 51 runner and two CLI tests, the
  positive type control and seven compile-fail checks, plus eight Python
  checks. The macro crate had no tests.
- `make check-ce` built all 12 examples and the unfiltered runner once in a
  disposable offline container. The 573,440-byte runner SHA-256 is
  `221990b30ff0426501fc3bcc9176d56c0b73673b005a864176122746966d3e74`.
  ARM little-endian PE, subsystem 9, entry RVA `0x1520`, only COREDLL.
  Imports include the wide environment queries, process launch, wait,
  termination, exit query, CloseHandle and dynamic lookup. CryptoAPI is
  optional at load time. Entry aligns SP to eight bytes and restores it.
  The provider call site saves six registers and reserves 48 bytes, passes
  the fifth acquisition argument on the stack and calls through BLX.
  The launch site saves r9 and passes the six trailing arguments on the
  stack. CAS retains exchange barriers on success and mismatch.
- ARM header probes checked CryptoAPI signatures, widths, flags and
  PROCESS_INFORMATION layout. Clang ignored stdcall on the intermediate
  ARM target. Rust retained its existing strict-align warning. Neither
  check proves ROM interworking or memory ordering.

### Stage 3.3 verified native runs

| Profile | Reported OS | Run | Journal SHA-256 |
| --- | --- | --- | --- |
| CERF, PXA270, Windows Mobile 6 Professional | CE 5.2.1235, platform 3 | `0446a5c5` | `50043288192573c7e7c48fb952e86d66c667ea1e35f83b76ea452c132245a372` |
| Physical HP iPAQ 214, PXA310, Windows Mobile 6 Classic | CE 5.2.1711, platform 3 | `0010c909` | `849ecb5ff3b6aa973384464b5777fa78ee7471b2f5fabbca6ff394140730f40e` |

Both journals are under `target/wince/bin/wt-<run>/test-results.jsonl`.
They match the manifest revision, build ID, SDK image, Rust version and
ARMv5TE architecture. The build ID was also recomputed from the source
tree. Both reports use the `unspecified` profile label. Device attribution
follows the supplied run mapping and the matching reported OS builds.

The host executable and the copy on the mounted iPAQ card
(`/Volumes/IPAQ/Sandbox/wince-test.exe`) match the manifest SHA-256 above.
CERF's configured host folder points to the host executable's directory.
The CERF journal identifies the build, and the staged host file supplies
the available byte-level evidence for that run.

Each journal contains the complete 135-case registry in order, matching
start and finish events for every planned case and a valid run-end record.
The analyzer reported 121 SDK passes, 14 matching supervisor self-tests,
zero unexpected failures, zero SDK skips and 135 confirmed cleanups per
run. The expected supervisor skip fixture matched on both. All 128 Stage
3.2 IDs were retained in order. The analyzer found no regressions against
CERF run `043391e6` or iPAQ run `000e3427`, respectively.

All seven added SDK cases passed on both ROMs, including UTF-16 transport
of lone surrogates, repeated child status and confirmed helper cleanup.
`collections.hashing.v1` checks hash consistency with either seed path
and records no provider result. CryptoAPI availability, the branch used
and entropy quality therefore remain unverified on each ROM. The provider
failure and cleanup checks above are host fixture evidence.

## Stage 3.4a networking and TCP

The Stage 3.4a runner contained **126 SDK cases and 14 supervisor self-tests**.
All 135 Stage 3.3 IDs remain in order. The five additions each run in a
separate child with the existing 30-second supervisor deadline and bounded
termination and reap. Only the socket cases need a TCP stack. They bind
`127.0.0.1:0` and use the assigned port, without Wi-Fi, DNS, a remote peer
or an external server. A blocked operation counts against the child deadline.

| Case | Expected observation |
| --- | --- |
| `net.addresses.v1` | Numeric IPv4 and IPv6 round trips, malformed input rejection, IPv6 transport rejection and error classification |
| `net.lifecycle.v1` | Repeated startup and teardown, overlapping listeners, immediate rebind of a dropped listener with no connections |
| `net.transfer.v1` | Endpoint agreement, accepted stream usable after listener drop, empty I/O, 32 binary request/reply rounds of 257 bytes and shutdown of both directions |
| `net.half_close.v1` | Buffered bytes before peer EOF, reply after half-close and unexpected EOF on a further exact read |
| `net.errors.v1` | Duplicate bind returns 10048, original listener still works, send after write shutdown returns 10058 |

### Application contract

The initial [networking module](../crates/wince/src/net/mod.rs) re-exported stable
`core::net` address types and `AddrParseError`. Bind and connect take
`Into<SocketAddr>` for one endpoint. IPv6 returns `Unsupported` before
startup. A listener uses backlog five. Both owned and borrowed streams
implement SDK Read and Write. Flush adds no delivery guarantee. Local read
shutdown can produce a native error. Remote orderly closure yields EOF.
UDP, hostname resolution, ToSocketAddrs, timeout and nonblocking APIs,
cloning and socket options were deferred to Stage 3.4b.

Every socket, including an accepted connection, acquires a Winsock 2.0
reference. Startup errors come directly from WSAStartup. Other failures
capture WSAGetLastError before releasing resources. Unknown codes retain
their number with kind Other. Drop calls closesocket before WSACleanup.
Drop cannot surface release errors. Rebinding exercises port release and
does not measure kernel resource counts.

### Build and verification

[The C probe](../tests/winsock.c) checks CE 5.2 SDK header signatures,
constants and layouts alongside the [Rust assertions](../crates/wince-sys/src/winsock.rs).
Clang ignores the PASCAL stdcall attribute on this ARM target. The 14 calls
use at most four word-sized arguments or narrower integers and scalar returns.
The generated ARM code passes send and recv arguments in r0–r3 and checks
r0 for -1 before fetching the error. Startup uses a 400-byte WSADATA and
the inspected socket creation and accept frames preserve eight-byte stack
alignment. No callback or assembly calling convention adapter was added.
Vendor ABI, r9 preservation across ROM calls and ARM/Thumb interworking
remain subject to native validation.

`make test-host` passed formatting, 57 Rust tests, seven expected type
rejections and eight Python tests. Four networking tests cover portable
addresses, wire bytes and lengths, transfer bounds, and scripted failure
cleanup. The fixtures exercise startup failure, version mismatch, invalid
socket, bind/listen/connect failures and malformed accepted peer output.

`make check-ce` built all 12 examples and the unfiltered runner in a fresh
offline SDK. The runner is ARM WinCE PE, subsystem 9, entry RVA 0x1520
with the alignment thunk. COREDLL and WS2 are its only imported DLLs.
All 14 Winsock symbols were present in libws2.a and the runner imports.
None of the examples imported WS2. The existing strict-align compiler
warning remains. The builtins ordering checks passed.

- Source `6ee4724e85622eeeb2229ccd4c7520839ca6041d50f79c5e7f26fe7aec21f915-dirty`
- Build `2cfba71fbb69c5032c8e9f80169d67a3873b88bf36ab001c22bd56330d582486`
- SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`
- Rust 1.100.1 (`20ddd0171`), Cargo 1.100.1, profile `unspecified`
- Runner SHA-256 `6a78cb9a68b670b2a8caffab254435875ffd98986fe5cce0a85f67bc2d1ae5a2`

### Stage 3.4a verified CERF run

The supplied CERF journal at `target/wince/bin/wt-04778d73/test-results.jsonl`
reports CE 5.2.1235 platform 3 on the PXA270 Windows Mobile 6 Professional
profile. The journal profile field is `unspecified`. Device attribution
follows the supplied run mapping. Its SHA-256 is
`4123db9f464c376466e17c1b5535c83cd9147b9049aaf5813b1a58074c364e3a`.

Before the Stage 3.4b build, the original manifest, host EXE digest and
journal identity matched the Stage 3.4a record above. The journal plan
matched the 140 IDs in order. The analyzer found **126 SDK passes and 14
matching supervisor self-tests**, 140 confirmed cleanups, zero unexpected
failures, zero SDK skips and no regressions against CERF run `0446a5c5`.
All five Stage 3.4a networking cases passed. The journal, host EXE,
manifest and PE inspection were copied to `target/wince/archive/04778d73/`.
The physical Stage 3.4a run was deferred. Its TCP cases later passed on the iPAQ in the [final Stage 3.4 build](#stage-34-final-native-verification).

## Stage 3.4b networking

The original unfiltered Stage 3.4b runner contained **136 SDK cases and 14 supervisor self-tests**.
It retains the 140 Stage 3.4a IDs in order. Each addition runs in a separate
child with the standard 30-second supervisor deadline, termination and reap.
The suite uses ephemeral loopback ports and the native name `localhost`.
It needs no Wi-Fi, external server or LAN. No external DNS or LAN behavior
has been verified.

| New case | What it checks |
| --- | --- |
| `net.resolve.v1` | Numeric IPv4 and IPv6, malformed inputs and native localhost resolution with port preservation |
| `net.udp.v1` | Datagram boundaries, binary and empty payloads, source address |
| `net.udp_connected.v1` | Unconnected peer error and connected bidirectional traffic |
| `net.connect_timeout.v1` | Zero rejection, timed loopback connect and data transfer |
| `net.tcp_timeout.v1` | TCP option round trips, disabling the send timeout and idle read expiry |
| `net.tcp_backpressure.v1` | Send timeout against a peer that never reads, capped at 1,024 writes of up to 4 KiB |
| `net.udp_timeout.v1` | UDP option round trips, disabling the receive timeout and idle receive expiry |
| `net.nonblocking.v1` | WouldBlock from accept, TCP read and UDP receive, shared mode and return to blocking |
| `net.options.v1` | TCP_NODELAY, SO_ERROR, SO_BROADCAST and CE IPv4 TTL |
| `net.clones.v1` | Address-list retry, listener and stream survival, last-close EOF, UDP port retention and rebind |

### API and platform limits

- [ToSocketAddrs](../crates/wince/src/net/addr.rs) accepts socket addresses,
  IP/port tuples, references, address slices, strings and host/port tuples.
  Numeric parsing is local. ASCII hostname lookup calls blocking IPv4
  `getaddrinfo`, copies the addresses, then calls `freeaddrinfo` before
  Winsock cleanup. No IDNA conversion or DNS deadline. Bind and connect
  try candidates in order and return the last error. Empty lists yield
  InvalidInput. IPv6 transport returns Unsupported.
- [UdpSocket](../crates/wince/src/net/udp.rs) supports bind, connect, send,
  recv, send_to, recv_from and local/peer addresses. send_to uses only the
  first result. An empty datagram is valid. An undersized receive buffer
  can produce WSAEMSGSIZE and discard excess bytes. No multicast APIs.
- [Socket controls](../crates/wince/src/net/options.rs) include nonblocking
  mode, take_error and unicast TTL on all three types, TCP stream nodelay
  and UDP broadcast. The SDK's libws2.a lacks WSADuplicateSocket.
  try_clone shares one socket through Arc. All owners share options, mode,
  pending errors, queues and shutdown. Only the last drop closes the socket
  and releases its startup reference. No independent raw handle is exposed.
- TCP connect_timeout sets FIONBIO on a private socket, waits on write and
  exception sets with select when needed, checks SO_ERROR and restores
  blocking mode before returning. Positive durations round up to microseconds
  with a signed 32-bit seconds limit. Failed attempts close the socket.
- The original TCP and UDP read/write timeout implementation used SO_RCVTIMEO and SO_SNDTIMEO. See the [replacement](#stage-34b-socket-option-follow-up). None
  disables the timeout. Positive durations round up to milliseconds through
  0xfffffffe. Zero and overflow return InvalidInput. The provider determines
  effective granularity and support. Unsupported options propagate native
  errors. A provider ignoring a timeout may trigger the supervisor deadline.
  Idle receive tests request 250 ms and reject expiry earlier than 100 ms.
  The TCP send test can fail if the stack absorbs all writes before blocking.
  UDP send expiry and real network connect expiry are outside loopback coverage.
- Native codes remain available through raw_os_error. WSAEWOULDBLOCK maps
  to WouldBlock, WSAETIMEDOUT to TimedOut, WSAENOPROTOOPT to Unsupported,
  and host-not-found/no-data to NotFound. A select deadline has no OS code.

### Stage 3.4b build evidence

`make test-host` passed formatting, 61 Rust tests (eight networking),
seven expected type rejections and eight Python tests. The host fixtures
cover resolver cleanup on success and malformed output, pending connect
success, deadline, refusal, short option output and final clone cleanup.
Host resolution uses a fixture. The CE child calls the native resolver.

`make check-ce` built the full runner and 12 examples in a fresh offline
SDK with the workspace CLI. The [C probe](../tests/winsock.c) verifies
all 22 signatures and CE constants including IP_TTL 7. Rust and C check
fd_set (260 bytes), timeval (8) and addrinfo (32) including field offsets.
All eight additional functions were present in libws2.a and the final PE.
The ARM WinCE PE has subsystem 9 and entry RVA 0x1520 with the alignment
thunk. Inspected sendto/recvfrom calls place arguments five and six at SP
and SP+4. select and socket options use SP for argument five. The sampled
frames preserve eight-byte alignment. Builtins ordering checks passed.
The existing strict-align warning and vendor ABI validation limits remain.

The linker pulls only referenced WS2 imports from the archive. None of the
12 non-networking examples imports WS2. The build checks hello-wince for
this property. Dynamic dispatch would require a lifetime policy for loaded
modules and function pointers without changing that result. The full runner
imports COREDLL and WS2 at load time. An absent ROM export can prevent
startup before a journal exists. Record any such loader error separately.

- Source `6ee4724e85622eeeb2229ccd4c7520839ca6041d50f79c5e7f26fe7aec21f915-dirty`
- Build `ec680eaae6f6e39b6a82e71d381044063fba2446e9989b0b7877efcad0bdbdae`
- SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`
- Rust 1.100.1 (`20ddd0171`), Cargo 1.100.1, profile `unspecified`
- Runner SHA-256 `4fc95a77ab98237e3ca8518d0a0971a1a4ab7bd778a0ea24fda0c0156bc6666e`

### Stage 3.4b socket option follow-up

CERF run `0526b80e` on the supplied PXA270 Windows Mobile 6 Professional
profile (CE 5.2.1235 platform 3, label `unspecified`) matches the original
build above. `make report` against `04778d73` returned a failing report
with **132 SDK passes, four SDK failures, 14 matching supervisor self-tests,
150 confirmed cleanups and zero SDK skips**. No previously passing ID
regressed. All four failures had a complete fail record, exit 1 and
WSAENOPROTOOPT (10042). The original
`target/wince/bin/wt-0526b80e/test-results.jsonl` has SHA-256
`ea3a6a52889893688640d07d2bd77f47c17814f3cdfb90e58a02494ffee517ae`.
A copy, the host EXE, manifest, PE inspection and ARM assembly are under
`target/wince/archive/0526b80e/`.

#### Diagnosis

The old journal contains a raw error per case without a call trace.
The first positive timeout calls below are reconstructed from the source
and archived assembly. Each passed 250 ms by pointer with optlen 4.
A zero duration was rejected in Rust before any socket option call.

| Failed case | First native option request |
| --- | --- |
| `net.tcp_timeout.v1` | TCP setsockopt, SOL_SOCKET (0xffff), SO_RCVTIMEO (0x1006) |
| `net.tcp_backpressure.v1` | TCP setsockopt, SOL_SOCKET (0xffff), SO_SNDTIMEO (0x1005) |
| `net.udp_timeout.v1` | UDP setsockopt, SOL_SOCKET (0xffff), SO_SNDTIMEO (0x1005) |
| `net.options.v1` | Starts with TCP_NODELAY. The failing step within this case cannot be recovered from the original journal. |

Microsoft's CE 5.0 [setsockopt](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/aa450935%28v%3Dmsdn.10%29)
and [getsockopt](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms890305%28v%3Dmsdn.10%29)
documentation excludes the native timeout options. Depending on these
options was an SDK implementation error. The presence of their constants
in a header does not establish support. The specific CE 5.2 provider
still needs native verification.

The [Windows Mobile 6 Professional SDK Refresh](https://www.microsoft.com/en-us/download/details.aspx?id=6135)
winsock2.h and ws2tcpip.h (UNDER_CE branch), Ws2.lib, the bundled CE
headers and libws2.a agree on the relevant ABI and symbols. Option levels
and names are 32-bit ints. The set call takes a const byte pointer and
an int length. The get call takes writable storage and an in/out int pointer.
The inspected ARM calls pass the fifth argument at SP. Boolean and integer
storage is four bytes. FIONBIO uses a long command and u_long pointer.

The combined options case still requires every check. It sets and reads
TCP_NODELAY (6, 1), reads SO_ERROR (0xffff, 0x1007), sets and reads
SO_BROADCAST (0xffff, 0x20), then sets and reads IP_TTL (0, 7).
The CE header assigns 4 to IP_MULTICAST_LOOP. Substituting 4 for TTL
would touch a different setting. No binding mismatch was found. The
revised failure record names the operation, protocol, level and option
and preserves the raw code. Unsupported options remain failures.

#### Shared deadlines

The [data path](../crates/wince/src/net/deadline.rs) uses
[ioctlsocket](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms891129%28v%3Dmsdn.10%29)
and [select](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/aa450882%28v%3Dmsdn.10%29).
A positive timeout or explicit nonblocking request enables FIONBIO before
publishing the setting. Once enabled on a shared data socket, native
nonblocking mode stays enabled. Clearing a timeout restores unlimited
waiting in that direction. Explicit nonblocking mode overrides both
timeouts and performs one attempt. Listener accept mode and private TCP
connect setup keep their native controls.

Clones share atomic settings and a single close. Calls sample settings
at entry. Changing them does not cancel an in-flight call. No lock spans
I/O. Only WouldBlock from the data operation triggers a readiness wait.
Each retry rebuilds the descriptor set and deducts elapsed GetTickCount
time across counter wrap. Timed waits use at most 60 seconds per select.
A deadline returns TimedOut without an invented OS code. EOF, successful
partial transfers, zero-byte datagrams and other errors return immediately.
The deadline applies per scalar call. A multi-call read_exact or write_all
has no overall deadline. Tick resolution, scheduling and suspend can
affect elapsed time. UDP send expiry and real network connect expiry
remain unverified.

The full runner retains all 150 IDs in order and appends
`net.shared_timeout.v1` for **137 SDK cases and 14 supervisor self-tests**.
It checks timeout and nonblocking policy across clones, two readers for
one byte, and reuse after clearing the deadline. The original TCP send
pressure test now also rejects an immediate timeout. The existing
supervisor deadline and cleanup rules still apply.

#### Revised build and manual verification

`make test-host` passed formatting, 64 Rust tests, seven expected type
rejections and eight Python tests. Scripted host cases cover stale
readiness, counter wrap, separate budgets, failed mode setup, nonblocking
precedence, unlimited waiting and select failure. `make check-ce` built
all 12 examples and the runner with Rust/Cargo 1.100.1, the source revision
and SDK image recorded above. The ARM WinCE PE uses subsystem 9 and entry
RVA 0x1540 with the alignment thunk. All 22 WS2 imports and COREDLL
GetTickCount are present. The builtins ordering checks passed. The pinned
strict-align warning remains.

- Build `fc243100526920419703c3b4e0de37438892807b78315fdd944c0ffbd8402af1`
- Runner SHA-256 `3027d7cbc3b1cc48763d2d3a9e17ea5c0682a1e2221d2ebec55124031e6b98ad`

CERF verified the timeout revision in run `055c4911`. The
[UDP TTL capability record](#stage-34b-udp-ttl-capability) describes
its one remaining failure.

### Stage 3.4b UDP TTL capability

CERF run `055c4911` on Windows Mobile 6 Professional (CE 5.2.1235
platform 3) matches the timeout revision above. The journal confirms
136 of 137 SDK passes, 14 matching supervisor self-tests, 151 confirmed
cleanups and zero skips. All three timeout failures from `0526b80e` and
the new shared timeout case passed. The sole failure was
`net.options.v1` at UDP `setsockopt(IPPROTO_IP=0, IP_TTL=7, 37)`.
The call returned `WSAENOPROTOOPT` (10042), mapped to `Unsupported`.
TCP_NODELAY, SO_ERROR and SO_BROADCAST checks completed before that call.
The run did not reach the TTL getter.

The original journal is at `target/wince/bin/wt-055c4911/test-results.jsonl`
with SHA-256 `5d0655d76ba9b92b880649adef9b0e4d7a9b1ac6d86e736ae90ec0536eaecd65`.
The journal, EXE, manifest and PE inspection are also under
`target/wince/archive/055c4911/`.

The Windows Mobile 6 Professional SDK's `UNDER_CE` definitions and the
bundled CE header check agree on `IPPROTO_IP=0` and `IP_TTL=7`.
The option buffer holds one 32-bit integer in native byte order.
The ARM call supplies its pointer and an `int` length of four to
`setsockopt`. The getter uses a writable four-byte buffer and an
in/out `int` length pointer. These match the CE signatures and
the linked WS2 imports. The CE documentation defines 10042 as an
unknown or unsupported option for the socket or provider. The
observed limitation is scoped to the UDP setter on this ROM.
[CE setsockopt](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/aa450935%28v%3Dmsdn.10%29) ·
[Windows Mobile 6 Professional SDK](https://www.microsoft.com/en-us/download/details.aspx?id=6135)

The revised runner retains all 151 IDs. `net.options.v1` requires the
TCP_NODELAY, SO_ERROR and SO_BROADCAST checks on every run. It verifies
that an invalid TTL returns `InvalidInput` and probes the valid UDP
setter. A successful set requires readback of 37. A rejected set
must return both `Unsupported` and raw code 10042. A readable TTL must
retain its original value after the rejected set. If the getter is
also unavailable, it must consistently return the same exact error.
Other errors and inconsistent readback fail the case.

A completed capability check records the observed path in the journal's
`finish.diagnostic` field. The case counts as a pass with confirmed
cleanup and exit zero. The native capability error appears in the
diagnostic text, with the terminal OS error field reserved for failures.
The public TTL wrappers continue to forward provider results.

Formatting, 66 Rust tests, seven expected type rejections and eight
Python tests passed. The host fixtures exercise supported TTL, exact
unsupported errors, changed values after rejection and rejected success
records. The runner and all 12 examples built and linked with the pinned
Rust/Cargo 1.100.1 SDK. PE entry, subsystem and Winsock imports passed
inspection. The existing strict-align warning remains.

- Build `11f5208d241b2d55e9540dff617f533abae0285e6765557c1d4470aae65eb757`
- Runner SHA-256 `b02a1b6309503ea38f96b8b554bd1ef43c503436dd9e6f97fdfb97af64319c08`

### Stage 3.4 final native verification

| Profile | Reported platform | Run | Journal SHA-256 |
| --- | --- | --- | --- |
| CERF, PXA270, Windows Mobile 6 Professional | CE 5.2.1235 platform 3 | `05661515` | `990a6239fee2525e8dc5fd99a3c33c7ae5c4c62d3ccfcd1860fe582e35301ae4` |
| Physical HP iPAQ 214, PXA310, Windows Mobile 6 Classic | CE 5.2.1711 platform 3 | `0013b636` | `915ed386a1af2f8d66c59a7b8a2cd8a10fe151149013b4ceb11c9bf35abf8c5f` |

Both journals match the final build above, including the source revision,
SDK image, Rust version and ARMv5TE architecture. The build identifier
was recomputed from the source inputs. The host EXE and the mounted iPAQ
copy at `/Volumes/IPAQ/Sandbox/wince-test.exe` match the manifest SHA-256.
The physical journal also matches the card and ZIP copies. CERF identifies
the build through the journal and matching host artifact. Both journals
label the profile `unspecified`. Device attribution follows the supplied
run mapping and reported OS builds.

Each journal contains all 151 registered IDs in order, matching starts and
finishes, 137 SDK passes, 14 matching supervisor self-tests, 151 confirmed
cleanups, zero unexpected failures and zero SDK skips. The deliberate
supervisor skip fixture matched. The analyzer found no regressions against
CERF runs `055c4911`, `04778d73` and `0446a5c5`, or physical runs
`0010c909` and `000e3427`. The original reports remain under
`target/wince/bin/wt-<run>/`. The final journals, EXE, manifest and PE
inspection are also archived under `target/wince/archive/<run>/`.

The runs exercise IPv4 TCP and UDP over loopback, native localhost
resolution, nonblocking I/O and socket options. TCP and UDP read/write
timeouts use nonblocking attempts and readiness waits. Concurrent clones
share one socket and its settings. Each operation samples its timeout
policy at entry, and retries after a readiness race use the remaining
budget. The shared-reader timeout and last-owner cleanup cases passed.

Both ROMs returned `WSAENOPROTOOPT` (10042) for the UDP `IP_TTL` getter
and setter. The capability diagnostic appears in `net.options.v1`, which
also verified `TCP_NODELAY`, `SO_ERROR` and `SO_BROADCAST`. The TTL API
forwards the provider error. The result is specific to the tested UDP
operations and ROMs.

IPv6 remains limited to address representation and parsing. External DNS,
LAN connectivity, UDP send timeout expiry, and connection deadline expiry
against a remote peer remain unverified. Timing across suspend remains
unverified.

## Stage 3.5 callbacks, atomics and regression checks

The full candidate preserves the first 151 IDs in order, checked against
HEAD and both archived Stage 3.4 plans. Seven new child cases bring the
plan to **158 cases, 144 SDK checks and 14 supervisor self-tests**.
[Inventory](../tests/inventory.json) entries distinguish earlier matches
from pending cases. Earlier journals and their known failures remain
historical evidence.

### What changed and what to observe

| New case | Check |
| --- | --- |
| `abi.registers.v1` | Synthetic caller tests both word-aligned SP residues and both ARM and Thumb return states. Checks four input registers, aligned Rust SP, exact restored SP, r4–r11 including r9, and the returned word. Also calls the exception filter with null information and expects zero. |
| `abi.worker.v1` | CE CreateThread passes an opaque token. The worker samples the incoming SP and LR from the adapter and checks Rust alignment. A finite wait and GetExitCodeThread verify the high-bit DWORD result. The handle is closed on all normal and error returns. |
| `abi.window.v1` | Registers a private class, creates a hidden window, sends a synchronous message and reenters the procedure with a second message. Checks signed and unsigned arguments, aligned Rust stack, high-bit LRESULT and nonvolatile registers across the complete SendMessageW call. Checks destruction and unregister. No interactive UI or message loop. |
| `atomic.fence_publication.v1` | 512 rounds of release fence, relaxed flag store/load and acquire fence. The payload is a separate relaxed atomic. Acknowledgement prevents overlap between rounds. |
| `atomic.contended_lanes.v1` | Two participants start together and perform 1,023 byte additions and 1,023 halfword compare-exchanges in one aligned word. Check prior values, wrap, final counts and an untouched neighbor. |
| `ffi.push_once.v1` | A changing AsRef supplies a low surrogate followed by a suffix. Joining it to a high surrogate must use the first view throughout. Also checks a second ordinary split pair. |
| `net.policy_race.v1` | On idle UDP loopback a clone cycles between a 10 ms budget and nonblocking mode. Every published state is bounded. Receives must time out or return WouldBlock. An unlimited wait hits the independent child deadline. |

The [callback probes](../tests/wince-test/src/abi.rs) use the same
[ARM adapter](../crates/wince-runtime/src/lib.rs) as the SDK worker,
dialog and optional exception filter. In the two native entry cases,
`finish.diagnostic` records incoming SP modulo eight (0 or 4) and the
return state indicated by LR bit zero. The window note is for the outer
custom message. Both nested and outer returns are checked. The synthetic
Thumb landing pad exercises return interworking without requiring a
Thumb ROM caller. A null exception argument does not exercise OS delivery.

The socket policy replaces the separate atomic loads described in Stage
3.4. The SDK now copies mode and both budgets under one short mutex.
Enabling FIONBIO precedes publication and native nonblocking mode stays
enabled. No policy lock spans ioctl, transfer, select or a retry. The
snapshot determines the entire scalar call. Changing settings does not
cancel it. The host uses a standard mutex in place of a CE critical section.
Host tests force the old read/update ordering on a snapshot and race
clones through scripted send and receive calls. A null select timeout
would fail the scripted checks. Existing mode failure, tick wrap and
stale readiness tests remain in the suite.

### Stage 3.5 build record

- Revision `6bc4132304dfee9dbae3fe2f2587757eb3b7ef9c30b5f9e2f7487c29c7cc809b-dirty`
- Build `a35a61df6b96f3b2c25000e02c54bd9e570293ed4beb5cb215aa8686b701c7dd`
- SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`
- Rust/Cargo 1.100.1, rustc `20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`,
  LLVM 23.1.5, Linux ARM64 host, clang-16, ARMv5TE Linux intermediate target.
- Full `target/wince/bin/wince-test.exe`, 615,936 bytes, SHA-256
  `9b26777848c11eee4a7eb9748c479ca659304ea1a352d6acdccf03e091fdb8e8`.
  Default arguments empty, profile `unspecified`.

| Level | Evidence |
| --- | --- |
| Implemented | Shared ARM callback adapter, string and socket fixes, regression cases and stronger build checks. The [ordering audit](audit.md#stage-35-implementation-follow-up) found no additional verified lowering defect. The interlocked implementation is unchanged. |
| Host-tested | `make test-host` passed formatting, 69 Rust tests (2 patcher, 67 harness, zero macro), seven expected type rejections and eight Python tests. Clang accepted the ARM CE 5.2 [callback and interlocked declarations](../tests/callbacks.c) and Winsock checks. The ARM cases require native execution. |
| Cross-compiled and linked | `make wince-test` and `make check-ce` produced the same runner digest. All 12 examples and the runner passed PE checks. Runner PE32 ARM WinCE, subsystem 9, entry RVA `0x1894`, COREDLL and WS2 imports. Pinned `+strict-align` still emits its unstable feature warning. |
| Emulator-tested | CERF run `065b80f5` passed. |
| Physical-device-tested | Physical HP iPAQ 214 run `0017580f` passed. |

[Build checks](../tests/sdk.sh) retain evidence in
`target/wince/inspection/`. The callback listings check the linked save,
alignment, call, restore and state-aware return sequence, including 45
runner worker trampolines. `abi-callers.txt` shows the register comparisons.
`abi-thumb.txt` decodes the return pad at VA `0x1182c` as Thumb `bx pc`
and `nop`. Linear ARM decoding calls this word undefined. The archive had
only InterlockedExchange and InterlockedCompareExchange unresolved.
Nine helper listings cover all observed runner `__sync` call names, including
the aligned load retry, separately fenced mismatch and success exits,
RMW loops and standalone fence. A text scan of all program assembly found
no selected post-ARMv5 exclusive/barrier instructions, LDRD/STRD, VFP
loads/stores, SVC/SWI, Linux helper literals or TLS access helpers.
These checks cannot establish runtime ABI or hardware ordering.

### Manual acceptance on each profile

1. Preserve the manifest, inspection files and exact EXE. Verify the digest
   above before copying. Use the [routine batch](#routine-batch) separately
   on CERF PXA270, WM6 Professional CE 5.2.1235 and physical HP iPAQ 214
   PXA310, WM6 Classic CE 5.2.1711. Record actual ROM, emulator build,
   storage, power state and intervention. Launch without filters. Keep
   each exported directory and hash the original JSONL.
2. Compare only to the same device and ROM. With the local archives and
   the two exports saved under distinct names, run

   ```sh
   make report REPORT=results/cerf-35.jsonl BASELINE=target/wince/archive/05661515/test-results.jsonl
   make report REPORT=results/ipaq-35.jsonl BASELINE=target/wince/archive/0013b636/test-results.jsonl
   ```

3. Require the candidate build identity, 158 ordered starts and finishes,
   144 SDK passes, 14 matching fixtures including the deliberate skip,
   158 confirmed cleanups, no SDK skips and no regressions. Inspect the
   raw ABI notes even on success. Repeat the concurrency and callback
   cases under scheduling pressure on each profile. Retain every timeout,
   missing result or failed cleanup and investigate before promotion.
4. Separately verify vendor ABI details and the actual interlocked and
   scheduler contract for each ROM. A passing run establishes observations
   for that binary and workload only. It cannot certify memory ordering,
   exception delivery, arbitrary callbacks or future GUI ownership behavior.

### Stage 3.5 verified native runs

| Profile | Reported ROM | Run | Journal SHA-256 |
| --- | --- | --- | --- |
| CERF PXA270, WM6 Professional | CE 5.2.1235 platform 3 | `065b80f5` | `060a6a8179cea2a8f8e38e9ff12dc2e0be4ff9828333087ec01d0ea971d3ca7d` |
| HP iPAQ 214 PXA310, WM6 Classic | CE 5.2.1711 platform 3 | `0017580f` | `3ec59a3b4d2648697be2e0ae8c283f8d27701a3c71bcd194b22a6d95ef020d9a` |

Both journals match the build, revision, image, Rust version and ARMv5TE
architecture above. The host runner and mounted iPAQ executable match the
manifest SHA-256. The iPAQ journal also matches the mounted copy. CERF
identification comes from the journal, supplied profile mapping and matching
host build. Both journals report profile `unspecified`.

Each run matched the complete 158-case registry in order, with 144 SDK
passes, 14 matching supervisor self-tests, 158 confirmed cleanups, zero
failures and zero SDK skips. The existing analyzer found no regressions
against CERF `05661515` and iPAQ `0013b636`. The original reports remain
under `target/wince/bin/wt-<run>/`. Copies, the matching host EXE and build
inspection files are under `target/wince/archive/<run>/`.

On both ROMs the worker and window probes reported incoming SP modulo eight
of 4 and ARM return state. Both passed the aligned Rust entry and return
checks. The nested dispatch and synthetic ARM/Thumb register checks passed,
as did the fence publication, contended atomic lanes, UTF-16 concatenation
and socket policy cases. Exception filter null handling was tested directly.
OS exception delivery and general vendor ABI guarantees still require
separate evidence. The atomic runs sampled concurrency on these profiles.
The full-fence contract for the ROM interlocked implementation remains open.

## Host Cargo check and IDE follow-up

The host check and editor changes were verified in the working tree based on
revision `9db52faebb39be713c8aa978acaa0bb1b2d0e49b083e434883d86eb726f828a5`.
Workspace and all-targets checks passed on macOS, along with formatting,
69 Rust tests, eight Python tests and seven expected type rejections.

The isolated ARM build used the Stage 3.5 SDK image and Rust/Cargo 1.100.1.
All 12 example EXEs matched their Stage 3.5 hashes. The rebuilt runner
(SHA-256 `f11d583e86b52cbf69e449be4657faab44d270da47fd8768db7f7bbf8aef281f`)
retained the same 158 case IDs in order. Its executable code and imports
matched Stage 3.5 byte for byte, including the entry and callback code.
The binary differences were limited to build identity, diagnostic source
locations and the PE checksum.

The rebuilt runner was not executed on CERF or the physical HP iPAQ 214.
The [Stage 3.5 verified native runs](#stage-35-verified-native-runs) remain
the runtime evidence for both profiles.
