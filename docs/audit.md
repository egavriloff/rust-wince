# Rust WinCE SDK technical audit

## Stage 3.5 implementation follow-up

**Ready to start wince-ui development on the two reference profiles.** The two reproduced
source defects are fixed. Incoming ARM callbacks now have explicit stack
and register handling. A1 and A2 retain formal platform evidence requirements. Treat U1 as mandatory design work from the start. Cross-thread publication still depends on the interlocked contract.
The [pre-change decision](#stage-35-readiness-decision) below records the
original evidence and priorities. See the [build and manual checks](compatibility.md#stage-35-callbacks-atomics-and-regression-checks)
for the exact binary and seven appended cases.

| Finding | Current disposition | Remaining evidence |
| --- | --- | --- |
| A2 | Mitigated for the existing one-word and four-word callback signatures. Header, layout and linked instruction checks passed. | Both ROMs passed the isolated ABI probes. Confirm vendor register rules, including r9 during imported calls. Exception delivery remains unverified. |
| A1 | Existing lowering retained after inspection. No missing ordering call reproduced in the pinned helpers. Added branch checks and native regressions. | The CE sources cited below do not promise the full fence semantics required by Rust. Keep threaded safety claims conditional on that contract. |
| F3 concatenation | Fixed in [OsString::push](../crates/wince/src/ffi/os.rs). A single borrowed view supplies the prefix, first code unit and suffix. | Host regression and both native runs passed. Disk acceptance of lone surrogates remains independent. |
| Socket policy | Fixed in [deadline.rs](../crates/wince/src/net/deadline.rs). Mode and both directional budgets share a mutex. | Host snapshot and concurrent transfer tests passed. Both ROMs passed the native Winsock policy race case. |

Both final runs recorded 144 SDK passes and 14 matching supervisor
self-tests with all 158 cleanups confirmed. Both worker and window
entries observed SP modulo eight of 4 and ARM return state. Synthetic
ARM/Thumb returns, nested dispatch, fence publication, contended lanes,
UTF-16 concatenation and concurrent socket settings passed on both
profiles. See the [verified native runs](compatibility.md#stage-35-verified-native-runs).

**A2 boundary.** The [runtime adapter](../crates/wince-runtime/src/lib.rs)
now covers thread start, the dialog WNDPROC and the optional runner
exception filter. It requires a word-aligned, writable incoming stack and
at most four integer or pointer words. It saves r4–r11 and LR, keeps
r0–r3 intact, aligns down and passes original SP and LR in two stack
slots for the probes. The Rust body receives an eight-byte-aligned stack.
The adapter restores the saved frame through r4, leaves r0 intact and
returns with `bx lr`. The process entry keeps its existing dedicated thunk.
The [Arm procedure call standard](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst)
defines the Rust-side public stack alignment and permits platform-specific
r9 use. Saving r9 on return does not reserve it while Rust is executing.
The compiler uses it as a working register. No incoming stack arguments,
aggregate or floating returns, or unwinding are supported by this adapter.

**A1 contract.** Reviewed the pinned `core/src/sync/atomic.rs` and
`compiler-builtins/compiler-builtins/src/sync/arm_linux.rs` against the
[patch](../crates/cargo-wince/src/atomics.rs) and generated code. Rust
requires atomicity even for Relaxed. An acquire observing a release or
its release sequence publishes earlier writes to subsequent reads. Failed
CAS is a load and must honor its failure ordering. Release and acquire
fences need a connecting atomic observation. SeqCst additionally requires
a single consistent order for those operations. These requirements extend
to safe consumers such as Arc, OnceLock, TLS initialization and worker results.

| Pinned ARM lowering | Evidence and dependency |
| --- | --- |
| Relaxed word access | Aligned ordinary loads/stores can be emitted directly. They require indivisible coherent access and supply no publication by themselves. |
| Acquire and SeqCst loads, failed CAS | CAS with zero expected and replacement can read a nonzero value and take the mismatch exit. Both exits execute an exchange after the observed load. |
| Successful CAS, release stores and RMW | Exchange precedes the aligned load. The CE compare-exchange retries from the load on contention. A final exchange precedes return. Subword updates mask and merge the containing word and retry on any changed lane. |
| Standalone fence | `__sync_synchronize` exchanges an aligned stack word. Compiler ordering and a real platform barrier for other addresses are both required. |

The [LLVM libcall contract](https://llvm.org/docs/Atomics.html#libcalls-sync)
sets the backend requirement. The CE 5.0 [exchange](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms933771%28v%3Dmsdn.10%29)
and [compare-exchange](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms933769%28v%3Dmsdn.10%29)
references describe atomic operations on the target variable. Exchange
requires word alignment and excludes noncached memory. They do not establish
ordering of unrelated locations on these CE 5.2 ROMs. Require implementation
or vendor evidence covering the CPU, scheduler, coherent cacheable process
memory, aligned loads and interlocked operations on each profile. The
existing exchange calls remain a platform assumption. Stress can expose
a violation but cannot certify ordering. No SMP, MMIO or DMA claim.

**Scope for the next stage.** U1 is a mandatory wince-ui design requirement.
Define thread ownership, reentrancy, state detachment, destruction and
message-loop/quit behavior before safe controls. The hidden dispatch test
is strictly an ABI probe. Markdown save recovery belongs to the application.

## Stage 3.5 readiness decision

Reviewed clean source `6bc4132304dfee9dbae3fe2f2587757eb3b7ef9c30b5f9e2f7487c29c7cc809b`.
This pre-change review superseded the original recommendations. The [original findings](#prioritized-findings),
API tables and dated follow-ups below retain their historical scope. Use the
[current inventory](../tests/inventory.json) for implementation status.

**Hold wince-ui implementation.** The SDK supports small headless applications
on the two tested profiles. No confirmed P0 memory corruption or critical
correctness defect emerged in this review. Two P1 gaps apply even to a
single-threaded GUI, the incoming callback ABI and a reentrant window
ownership contract. A third applies before relying on cross-thread publication.
Passing native tests reduce uncertainty but cannot establish those contracts.

**Local Markdown editor.** The SDK can represent native names and read,
edit in memory and write bounded UTF-8 documents. It is ready for document
logic and disposable-file tests. A user-facing editor still needs the GUI
gates and a demonstrated way to recover the last good document after a
failed save. Networking is independent of these decisions.

### Evidence for this review

| Level | Result and scope |
| --- | --- |
| Implemented | Documentation review only. Traced the five crates, examples, runner, build scripts and inventory. Spot-checked pinned Rust sources and CE declarations. No implementation or test changes. This is a source review of the principal safety boundaries, not a proof of all safe inputs or schedules. |
| Host-tested | `make test-host` passed formatting, the Clang ARM Winsock header checks, 66 Rust tests (2 atomic patcher, 64 runner, zero macro tests), seven expected type rejections and eight Python tests. One separate ephemeral host probe reproduced the string issue below. Host doubles do not run COREDLL. |
| Cross-compiled and linked | Ran [tests/sdk.sh check-ce](../tests/sdk.sh) offline with a read-only checkout and separate temporary output, preserving existing archives. Rebuilt the workspace CLI and adapted builtins. All 12 examples and the runner passed ARM WinCE PE, subsystem 9, entry symbol, alignment thunk and import checks. Runner entry RVA `0x1540`, COREDLL and WS2. Hello had no WS2 import. |
| Emulator-tested | **Historical** CERF PXA270, WM6 Professional, CE 5.2.1235, run `05661515`. Rechecked the archived report and binary. Fresh EXE pending manual deployment and execution. |
| Physical-device-tested | **Historical** HP iPAQ 214 PXA310, WM6 Classic, CE 5.2.1711, run `0013b636`. Rechecked the archived report and binary. No live hardware session or fresh EXE run. |

Build identities for the offline ARM64 Linux SDK with clang-16, Rust/Cargo
1.100.1, rustc `20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`, LLVM 23.1.5

- Image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`
- Shared source/selection digest `11f5208d241b2d55e9540dff617f533abae0285e6765557c1d4470aae65eb757`
- Fresh runner SHA-256 `e2c4948902c28c3b4e93a7827864c1bff4e0936636e3e1589fc1064295eb0c91`
- Both archived runners SHA-256 `b02a1b6309503ea38f96b8b554bd1ef43c503436dd9e6f97fdfb97af64319c08`

The 12 example hashes match the archived manifest. The runner embeds the
revision separately. Both archives report `6ee4724e…-dirty` and profile
`unspecified`. The current revision is present in fresh runner assembly.
The build digest excludes that revision, image and toolchain inputs.
Do not transfer execution evidence by build digest alone.

Recomputed both journal hashes against the [Stage 3.4 record](compatibility.md#stage-34-final-native-verification)
and ran `make report` on each local `target/wince/archive/<run>/test-results.jsonl`.
Both plans and finish sequences match all 151 current registry IDs in order.
Each had **137 SDK passes, 14 matching fixtures, 151 confirmed cleanups,
zero unexpected failures and zero SDK skips**. Fixtures include one intentional
skip, one failure, two panics, five abnormal exits, one timeout and four passes.
Cleanup confirms supervision within the protocol, not a system-wide handle census.
Profile attribution follows the recorded device mapping and OS builds.

Of 59 inventory families, 51 link tests. The 141 distinct linked IDs cover
all SDK cases and four fixtures. Eight families have no linked cases.
The top-level `native_verification` still points to Stage 3.1. The dialog
row maps only to runner success and stack alignment. Neither exercises
focus, dispatch, controls or destruction. Preserve the [interrupted first run](compatibility.md#first-cerf-run-0345a8ef),
[Stage 3.1 faults and file failures](compatibility.md#stage-31-cerf-failures-and-follow-up)
and [network failures](compatibility.md#stage-34b-socket-option-follow-up).
The later passes cover corrected scenarios. The original loader alignment
diagnosis remains inferred.

### Disposition of every original finding

Priority here measures remaining work. P0 means a critical safety or
correctness defect, P1 blocks the indicated UI work, P2 is non-blocking
SDK debt and P3 is optional. A P1 verification gap does not imply a
reproduced fault. Resolved applies to the original failure within the stated scope.

| ID | Status | Remaining priority | Evidence and action |
| --- | --- | --- | --- |
| A1 | Mitigated | P1 for threaded UI | The missing mismatch barrier call is fixed. Establish what the ROM calls guarantee before relying on publication. |
| A2 | Mitigated | P1 | Process and worker thunks align SP. Window and exception callbacks still enter compiled Rust directly. Validate the incoming convention. |
| R1 | Resolved | P2 follow-up | One-shot panic reporting, exit 101 and independent timeout handling distinguish worker panic from hangs. Normal macro return is still zero. Applications must explicitly signal failure. Test exception delivery separately. |
| PROC1 | Resolved | P2 follow-up | Bounded wait, kill, finite reap, cached status and explicit close are available. The supervisor rechecks timeout, waits up to three seconds after termination requests and stops on unconfirmed cleanup. Exercise handle pressure and interrupted launches. |
| F1 | Mitigated | P2 | Exclusive, single-writer reports check writes and sync each event. Public append still separates seek and write. Test competing handles and failed sync before depending on storage guarantees. |
| F2 | Resolved | — | Both file demos now require successful directory creation. Runner scratch is newly owned per attempt. Removal rejects roots and parent traversal. Retain failed scratch and exclude concurrent tree replacement. |
| S1 | Unresolved | P2 for single-thread UI | Event failures still reach panic in channel, parking and guard paths. Resolve before using these as a required GUI wakeup mechanism. |
| B1 | Mitigated | P2 | Patch anchors and helper checks now fail on selected drift. Strict alignment still warns, converter coverage is incomplete and Linux target assumptions remain. |
| B2 | Mitigated | P2 | Isolated builds and manifests improve comparisons. Mutable image inputs, fixed CLI outputs and incomplete CI checks remain. |
| F3 | Mitigated | P2 | Literal wide paths, enumeration and buffered I/O improved. Path semantics, provider behavior and the concatenation defect below limit parity. |
| T1 | Mitigated | P2 | The supervisor uses finite native waits and wrapping ticks independently of SDK Instant. QPC and wall-clock conversion still assert success. Measure suspend, resolution and failure behavior. |
| U1 | Unresolved | P1 | The private dialog loop and fixed class have no general lifetime or reentrancy contract. Define it before exposing safe windows. |

### P1 decisions before GUI work

1. **A2 — prove incoming callbacks.** [Entry](../crates/wince-macros/src/lib.rs)
   and [worker](../crates/wince/src/thread/spawn.rs) save r4/LR, round SP
   down to eight bytes, restore SP and return via `bx lr`. Fresh dialog
   assembly for [window_proc](../crates/wince/src/text_dialog.rs) pushes
   r11/LR then can call DestroyWindow. The [exception filter](../tests/wince-test/src/child.rs)
   subtracts 24 bytes on its reporting path. Both preserve any incoming
   four-byte skew. The bundled WNDPROC declaration and COREDLL symbols
   agree with the intended four arguments and signed result. Incoming SP,
   r9 use and ARM/Thumb state remain unmeasured. Compare vendor C and Rust
   layouts and calls, including stack arguments, return values and saved
   registers. Measure before the prologue and inside Rust on both ROMs,
   including nested dispatch. Require guaranteed alignment or an independently
   tested adapter before accepting arbitrary Rust callbacks.
2. **U1 — define ownership and failure behavior.** The dialog borrows
   stock font and brush, owns class registration and the parent window,
   and relies on parent destruction for controls. It distinguishes message
   error, quit and dispatch and reposts quit. It ignores destruction and
   unregister failures, so cleanup can fail silently. A second registration
   can collide while the first is live. A stale HWND being reused is a
   risk, not an observed leak. Specify one UI thread and pump, class
   lifetime across windows, unique destruction, rollback after partial
   creation and final quit ownership. State must survive synchronous
   reentry and detach exactly once. Hold no exclusive Rust borrow or lock
   across native calls that can dispatch. Require manual evidence on both
   profiles for failed creation, two windows, nested close, reopen, resize,
   orientation, focus, Unicode input, quit propagation and stable resource counts.
3. **A1 — gate cross-thread publication.** Fresh 32-bit CAS disassembly
   shows InterlockedExchange at +0x24 before the load, compare-exchange
   at +0x40 with retry, and exchange on success (+0x5c) and mismatch
   (+0x80). The byte helper masks and merges the aligned word and uses
   r9 across the native call. Halfword, word, RMW and fence checks passed.
   Only the two interlocked imports remain undefined in the archive.
   [OnceLock](../crates/wince/src/sync/once_lock.rs) exposes initialized
   storage after acquire observes release. Arc, TLS slot publication and
   worker results also depend on correct ordering. Verify aligned atomicity,
   subword neighbor preservation and a full fence for unrelated memory
   from the actual COREDLL implementations and CPU/scheduler contract.
   Repeat publication, failed CAS and ordering stress under preemption on
   each profile. Until then keep GUI state thread-local and avoid depending
   on cross-thread sharing for safety. No SMP inference.

### P2 defects, risks and platform limits

**Socket policy race — source-confirmed interleaving, no native hang observed.**
[transfer](../crates/wince/src/net/deadline.rs) loads nonblocking and the
directional budget separately. Start with blocking policy and a finite read
timeout. A reader sees nonblocking false. Another clone enables nonblocking
and then clears the timeout. The reader now loads zero and can enter
`select` with a null timeout after WouldBlock. Neither the old nor the new
policy allowed unlimited waiting. Acquire/release on separate fields does
not make the pair coherent. Serialize configuration changes with policy
sampling or retry a versioned snapshot, releasing synchronization before
I/O. Add a deterministic interleaving test for both directions. Meanwhile
configure before sharing and avoid concurrent policy changes.

For stable settings, FIONBIO stays enabled after activation. Readiness
retries rebuild sets and debit wrapping ticks in slices of at most 60 s.
Timeouts are per scalar operation. A ready retry can succeed after elapsed
wall time exceeds the requested budget. DNS, multi-call transfers and
suspend have no end-to-end bound. Private connect checks SO_ERROR and
restores blocking mode. Arc keeps the socket live through calls, last drop
attempts close before WSACleanup, and resolver lists are freed on early
returns. Address lengths and transfer counts are checked. Loopback and
localhost evidence includes contending readers. External DNS, LAN,
remote connect expiry and UDP send expiry remain unverified. **Platform
limitation** on both ROMs is UDP TTL get/set error 10042, explicitly
confirmed in both journals. IPv6 transport is outside SDK scope.

**UTF-16 concatenation — host reproduced.** [OsString::push](../crates/wince/src/ffi/os.rs)
takes bytes from one `AsRef` call but reads the low surrogate from another.
With destination `[D800]` and a stateful argument returning `[DC00]` then
`"x"`, the pinned host probe returned `[D800, 0078]`. An empty second view
would reach `unwrap`. Borrow once and decode that same view. Add changing-view
and ordinary split-pair cases. This edge case does not establish corruption
of ordinary stable path arguments.

**Storage and editor safety.** The wide wrappers enforce one final NUL.
WTF-8 preserves isolated units. Literal paths reject NUL, wildcards and
more than 259 UTF-16 units, with extra space needed for searches.
Enumeration checks termination and child names, pairs searches with FindClose
and handles initial no-match. Native acceptance of isolated surrogates as
filenames remains volume-dependent. Keep the original OsString for identity.
Use lossy conversion only for display. Strict UTF-8 content decoding can
fail independently. Bound input before allocation and establish BOM, line
ending, embedded NUL and non-BMP selection behavior before editing.

[fs::write](../crates/wince/src/fs/mod.rs) truncates before writing.
[File](../crates/wince/src/fs/file.rs) clones share position and final
CloseHandle through Rc. File is neither Send nor Sync. Open it on the
owning thread. Flush buffered bytes explicitly, then sync the file.
Drop cannot report errors. MoveFileW supplies no SDK guarantee of atomic
replacement. **Editor release gate** — create an exclusive sibling, write,
flush, sync and close it, preserve a recoverable original during replacement
and verify reopening before declaring success. Test disk full, short write,
sharing conflict, sync/rename failure, interruption at each transition and
remount on internal and card storage. Never infer power-loss recovery from
a successful flush or delete the only good copy to make rename succeed.

**Runtime and synchronization.** [Allocator](../crates/wince-runtime/src/allocator.rs)
checks padding arithmetic and stores the original heap pointer before the
aligned result. Exercise over-alignment, reallocation and exhaustion on CE.
Native outputs reviewed include zeroed search and process records consumed
after success, writable command tails and checked file transfer lengths.
Command-line borrowing assumes stable terminated OS storage. Dynamic function
casts for the exception filter and hash provider depend on exact ROM
signatures. Seed fallback is predictable and successful hash tests do not
identify the provider path. Panic, explicit exit and forced termination skip
destructors. Reporting can fail during reentry or stalled storage.

Worker creation reclaims its boxed closure after saving the error on failure.
Scoped registration and draining retain native handles even for forgotten
joins. Joins can block indefinitely. Worker TLS disables keys before dropping
values and unlinks the slot before freeing state. Main and foreign threads
have no such return hook. Explicitly release UI resources before exit.
Boxed critical sections stay put, guards cannot move across threads and
condition waiters queue owned events before unlocking. Recursive Once
initialization and recursive reads behind a waiting writer can deadlock.
Failed broadcasts may wake only a subset. Inject event creation, wait,
signal and close failures, including inside Drop, and verify bounded
observation, state recovery or documented process abort. Keep blocking
joins, DNS and storage operations off the message pump.

**API and build reliability.** Spot checks against pinned std found familiar
File signatures but different thread guarantees. Path name and extension
return UTF-8 views where std returns OsStr. Use the SDK's `_os` accessors.
Path equality preserves spelling, boolean queries hide errors, args are
fallible snapshots, and join returns an I/O result without an unwind payload.
Treat these as explicit compatibility differences. Desktop paths, pipes,
working-directory services and unwind recovery remain outside the profile.

The fresh assembly scan found no selected exclusive, doubleword load/store,
hardware barrier, VFP load/store or syscall mnemonics, literal Linux helper
addresses or `__aeabi_read_tp` in the 13 program assembly files. This is a
text scan, not exhaustive linked-code validation. The ARM Linux intermediate
target, unstable strict alignment flag and [converter](../crates/cargo-wince/src/asm.rs)
still require review on any compiler change. Add converter fixtures for
section prefixes, nesting and TLS rejection. Run host and isolated CE checks
in CI, which currently formats and builds examples. Pin mutable Docker
inputs, record sysroot hashes and compare clean ARM64 and x86-64 builds.
Neither fresh image bootstrap nor remote CI was verified here. Use separate
output directories to avoid stale EXEs and preserve manifests before reuse.

**P3 optional improvements.** Index evidence per inventory family and
revision, preserve CERF revision, ROM and storage identity with each journal,
and collect repeated timing and resource distributions. Automating card
transfer and launch is optional.

## Historical audit baseline

Audited revision `d4e0754d2961806f00961f3de7d6447d04c16a749d39f9e468478e413f21bd3e`, 2026-12-26. Scope covers all 112 tracked files at that revision. The baseline was clean. Generated artifacts, local device state, ROMs and third-party source trees are outside the source inventory.

**Recommendation.** Keep the five-crate architecture and Docker pipeline. The SDK can produce small native executables. Before expanding its safe API, establish the ARM memory ordering contract, verify the OS boundary, and make failures observable. A test supervisor needs a dependable way to distinguish a completed child from a sleeping panic, a crashed child and a lost report.

- [Evidence and limits](#evidence-and-limits)
- [Prioritized findings](#prioritized-findings)
- [Native verification follow-up](#native-verification-follow-up)
- [Build and architecture](#build-and-architecture)
- [ARM and Windows CE boundaries](#arm-and-windows-ce-boundaries)
- [Runtime and SDK review](#runtime-and-sdk-review)
- [API inventory](#api-inventory)
- [Examples and verification](#examples-and-verification)
- [Compatibility testing design](#compatibility-testing-design)
- [Recommended sequence](#recommended-sequence)
- [Blockers, assumptions and open questions](#blockers-assumptions-and-open-questions)

## Evidence and limits

**Observed** means a command or inspection performed during this audit. **Source** describes the checked-in implementation or the pinned Rust source. **Risk** identifies an inference or possible failure. **Reported** refers to earlier project documentation. Recommendations and proposed tests have no implementation or passing result implied.

### Observed checks

Used the existing local Linux ARM64 `rust-wince-sdk:dev` image, ID `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`. Inspections and builds ran offline in disposable containers using committed input files, without mounting the host checkout. The host inside Docker was `aarch64-unknown-linux-gnu`. Rust was `1.100.1` (commit `20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`), Cargo `1.100.1`, rustc LLVM `23.1.5`. Clang 16.0.6 served as host linker driver and as a separate C layout probe. The CE assembler reported GNU Binutils 2.33.1.

| Check | Result | Boundary |
| --- | --- | --- |
| `make help` and dry run of emulator build, install and launch | Targets expanded. The expected source checkout was absent locally. | No emulator rebuild, card modification or application launch. |
| `cargo fmt --all -- --check` | Passed. | Root workspace only. |
| `cargo test --offline --locked -p cargo-wince -p wince-macros` | Passed with **zero tests** including macro doctests. | No native test coverage. |
| Rebuild workspace CLI, run all example builds, rebuild adapted archive and build all examples again | All 12 linked in both passes. Rust warned that `+strict-align` is unknown and unstable, still forwarded, and may become a hard error. | Existing image sysroot and WinCE tools. No from-scratch Docker or x86-64 build. |
| Cross `objdump -p` on 12 stripped executables | All reported `pei-arm-wince-little`, subsystem 9 and COREDLL.dll. Hello was PE32, entry RVA `0x1000`, image base `0x10000`, relocations stripped. | Header and import inspection cannot establish loader compatibility. |
| Cross `nm` and `objdump -dr`, Rust assembly probes | 68 distinct public foreign function names in `wince-sys` matched text symbols in `libcoredll.a`. Rebuilt builtins had two undefined symbols, both Interlocked functions. Found a compare-mismatch path without an explicit barrier. | Names do not establish signatures, memory semantics or ROM exports. |
| C and Rust compile-time size, alignment and selected offset checks | Agreed for the types [listed below](#layout-and-signature-checks). | Both used the intermediate ARM data model with the image's CE headers on the C side. |
| Temporary host fixtures for the converter and patcher | Assertions passed for skipping debug and handler data, resuming text and read-only data, rejecting a TLS section, rewriting builtins and rejecting a missing helper address. | Four assertions outside the repository. No persistent regression suite. |
| Temporary Linux host harness using unchanged source modules | All three functions in `examples/io/src/edge_cases.rs` passed. Quoting and parsing round-tripped 7,777 arguments. Two path differences reproduced. | Host allocator and standard library, no CE calls. No test harness added. |
| Repeat `build-builtins` in the same container | Different archive hashes. Byte comparison of successive outputs differed only in two archive date fields. | No evidence here of changed object code or of reproducible whole images. |

The original program assembly scan found no matches for the selected standalone mnemonics `ldrd`, `strd`, `ldrex`, `strex`, `dmb`, `dsb`, `isb`, `vldr`, `vstr`, `swp` or the two literal Linux helper addresses in the examples. This limited text scan misses conditional spellings, synthesized addresses and linked code. Disassembling a stripped image linearly can also decode literal pools as instructions.

### Repeating the build check

Run in a fresh SDK container with a clean copy of the workspace and the [host linker setting](../README.md#build-an-application). This version selects the locally built subcommand. The optional builtins step replaces the container's archive, so run it only in a disposable image instance.

```sh
set -eu
cargo fmt --all -- --check
cargo test --offline --locked -p cargo-wince -p wince-macros
cargo build --offline --locked --release -p cargo-wince
export PATH="$PWD/target/release:$PATH"
cargo wince build-builtins
for dir in examples/*; do
    pkg="$(basename "$dir")-wince"
    cargo wince build -p "$pkg" --release
    test -s "target/wince/bin/$pkg.exe"
done
arm-wince-mingw32ce-objdump -p target/wince/bin/*.exe
```

The loop uses the naming convention of this revision. The host experiment linked `wince-sys` as an rlib and included `io`, `fs`, `path`, `ffi`, the argument parser, quoting helper and I/O edge cases by path. It called `test_read`, `test_write` and `test_zero_capacity` with an asserting check function. It quoted every length-five string over double quote, backslash, space, tab, `a` and 😀 plus one empty string, joined them with spaces and compared the parsed vector. This deliberately exceeds a practical device command line. It tests the two algorithms together, without OS transport.

## Prioritized findings

Severity reflects the consequence and breadth of a failure. P0 requires resolution before relying on safe concurrency. P1 blocks trustworthy regression testing or risks data loss. P2 limits maintainability, coverage or application behavior. A high priority on a verification gap does not imply a reproduced device fault.

| ID | Priority and evidence | Finding and impact | Resolution criterion |
| --- | --- | --- | --- |
| A1 | P0 · observed lowering, open contract | Acquire and sequentially consistent loads can bypass the CE interlocked call. Publication through `OnceLock` and shared ownership depend on correct ordering. | Justify all success, mismatch and fence paths for the supported CPU and OS, or correct them before relying on publication. Add disassembly and target stress regressions. |
| A2 | P1 · observed layouts, open ABI | Linux EABI code calls CE directly. Layout checks cannot prove stack alignment, saved registers or incoming callbacks. ABI mistakes can corrupt memory. | Compare vendor layout and calling probes, including secondary threads and window procedures, on the reference ROM and iPAQ. |
| R1 | P1 · source | Panic sleeps indefinitely. Normal entry always returns zero. An error dialog can end in success and a worker panic can strand all waiters. | Establish noninteractive failure records, trustworthy process exit and independent timeout handling. |
| PROC1 | P1 · source | Child wait is infinite or a poll. No safe termination or bounded reap. A stopped supervisor may leave a running child. | Verify self-spawn, argument transport, known exit codes, kill races, wait-after-kill and repeated handle cleanup. |
| F1 | P1 · source | Append seeks and writes separately with sharing enabled. Concurrent log writers can overwrite data. Drop hides flush errors. | Use one report writer, checked writes and explicit sync. Specify append guarantees and test concurrent handles. |
| F2 | P1 · source | Filesystem tests reuse fixed names. Recursive removal can include pre-existing files. | Require a newly created, owned test subtree and guarded cleanup before unattended runs. |
| S1 | P1 · source | Channel operations and lock destructors unwrap event errors. Handle exhaustion or failed wakeups can permanently stall a process. | Inject event failures and verify consistent state, cleanup and observable failure. |
| B1 | P1 · observed warning and source | Code generation depends on unstable flags, a textual helper patch and a limited assembly translator. A compiler change can silently alter assumptions. | Track generated code, archive symbols, flags, and converter fixtures at the pinned version. |
| B2 | P2 · source and observed archive drift | Mutable build inputs, installed CLI reuse and shared output paths weaken comparisons across runs. | Record input revisions, isolate builds and compare normalized artifacts across hosts. |
| F3 | P2 · source and host observations | UTF-8 paths, pattern-based metadata, partial error mapping and buffering differ from std. | Define compatibility cases per operation, including invalid data, root and empty directories. |
| T1 | P2 · source | Clock APIs assert success. Timeout code relies on QPC progress. | Measure resolution, clock movement and suspend behavior. Give the supervisor an independent fallback. |
| U1 | P2 · source | Fixed-class dialog and private message loop do not establish ownership for a multi-window toolkit. | Define UI thread, reentrancy, lifetime and quit contracts before exposing general controls. |

## Native verification follow-up

The findings above describe the audited revision. At corrected build
`a97558d4bdff5f581b291a8de768e48b33deb483ad5ac2229bd548e6f53af41f`, the
physical iPAQ run `0009b005` (CE 5.2.1711) and CERF run `0350c237`
(CE 5.2.1235) each recorded 86 SDK passes, 14 matching fixtures and
confirmed cleanup for every outcome. The build, journal hashes and scope
are recorded in [Verified native runs](compatibility.md#verified-native-runs).

| Findings | Evidence from the two runs | Open questions |
| --- | --- | --- |
| A1, S1 | The revised ARM helpers passed the registered compare-mismatch, subword, sequential consistency and publication cases. Thread, lock and channel cases passed, including bounded and rendezvous scenarios. | The COREDLL memory-ordering contract, unsafe publication invariants, untested schedules and resource-exhaustion paths still require evidence. |
| A2 | The tested entry, thread and process calls ran successfully in the same ARM CE build on both profiles. | Vendor calling probes, incoming stack alignment, r9 and ARM/Thumb interworking remain open. |
| R1, PROC1, T1 | Panic and worker panic, explicit exit and result disagreement matched their fixture expectations. The deliberate hang was terminated and reaped. SDK self-spawn, bounded wait and kill cases passed. | Exception callback delivery, failure under handle pressure, and timing across suspend remain open. |
| F1–F3 | Both runs exported complete incremental journals. Enumeration, nested removal, scratch cleanup and the new empty-tree and invalid-input regressions passed on the tested volumes. | Concurrent append, storage exhaustion, power-loss durability, and broader filesystem and path semantics remain open. |

### Stage 3.1 follow-up

CERF `040606d4` (CE 5.2.1235) and the physical iPAQ `000c0096`
(CE 5.2.1711) each recorded 102 SDK passes and 14 matching supervisor
fixtures with confirmed cleanup for every outcome. The expanded I/O, CE
filesystem, OS string and path cases passed on both reference profiles.
The earlier CERF filesystem failures all passed in the corrected CERF run.
Build identity, journal hashes and the historical failures are in the
[compatibility guide](compatibility.md#stage-31-verified-native-runs).

| Findings | Stage 3.1 evidence | Remaining limits |
| --- | --- | --- |
| A2 | The ARM process entry thunk aligns SP before calling Rust. The native stack-alignment case passed on both profiles. | The original loader stack was unmeasured. The hypothesis for the earlier CERF faults remains inferred. Thread and window callback entry, vendor ABI details and interworking remain open. |
| F1–F3 | Both runs passed the registered buffered I/O, filesystem, path and OS string cases. Clone tests observed shared position, retained exclusive sharing, survival after dropping the original and a successful reopen after final drop. | Concurrent append, storage exhaustion, power-loss durability, broader filesystem behavior and acceptance of unpaired surrogates as disk names remain outside the tested scenarios. |

### Stage 3.2 follow-up

CERF CE 5.2.1235 and the physical iPAQ 214 CE 5.2.1711 each recorded 114
SDK passes and 14 matching supervisor self-tests, with all 128 cleanups
confirmed. [Stage 3.2 journals and build identity](compatibility.md#stage-32-verified-native-runs)

| Finding | Native evidence and remaining limits |
| --- | --- |
| A1, S1 | Existing atomic cases and new barrier, lazy publication and lock downgrade cases passed. The runs sample interleavings. The formal ordering contract for interlocked helpers remains open. |
| A2, T1 | Worker entry observed eight-byte Rust stack alignment. Named worker identity, parking and nested scoped joining passed, including forgotten handles. Actual stack reservation, general register and interworking probes, and resource limits remain open. |
| Thread-local storage | Isolation, recursive initialization rejection and teardown before join returned passed for SDK workers. The SDK has no destructor hook for main or foreign threads, and forced termination skips cleanup. |

### Stage 3.3 follow-up

Both reference profiles passed all 121 SDK cases and matched all 14
supervisor self-tests. Each run confirmed 135 cleanups and matched its
Stage 3.2 baseline without regressions. New cases exercised hash collections,
lossless environment strings, and bounded wide-argument self-spawn with
repeated status and explicit close. The hashing case accepts both seed paths,
so CryptoAPI availability and entropy quality remain unverified on each ROM.
The original inventory below retains the audit baseline. See the
[Stage 3.3 verification record](compatibility.md#stage-33-verified-native-runs)
and the [current inventory](../tests/inventory.json).

### Stage 3.4a follow-up

The original missing networking entry below now has a partial implementation.
[Networking and TCP](compatibility.md#stage-34a-networking-and-tcp) records
the Winsock header, import and ARM checks. CERF run `04778d73` passed
126 SDK cases, including all five networking cases, and matched 14
supervisor self-tests. The Stage 3.4a physical run was deferred.

### Stage 3.4b follow-up

[Networking](compatibility.md#stage-34b-networking) adds IPv4 UDP, host
lookup, shared clones, nonblocking mode, socket options and timeouts.
CERF run `0526b80e` passed 132 SDK cases and matched 14 self-tests.
Four cases returned 10042. CE 5.0 explicitly excludes native receive and
send timeout setters. The [socket option follow-up](compatibility.md#stage-34b-socket-option-follow-up)
uses readiness deadlines and keeps strict native option checks.
The final CERF and iPAQ runs each passed 137 SDK cases and matched 14
supervisor self-tests. Both verified that UDP IP_TTL get and set return
WSAENOPROTOOPT. TCP_NODELAY, SO_ERROR and SO_BROADCAST passed.
IPv6 transport remains unsupported. External DNS and LAN connectivity
remain unverified. [Final native verification](compatibility.md#stage-34-final-native-verification)

## Build and architecture

### Source map

The [root manifest](../Cargo.toml) uses resolver 3 and aborting panic profiles for dev and release. All 17 workspace packages are edition 2024. [Cargo.lock](../Cargo.lock) contains only workspace packages. The [sysroot project](../toolchain/sysroot/Cargo.toml) is a separate workspace with a minimal `no_std` library referencing `alloc`.

| Component | Role and boundary |
| --- | --- |
| [cargo-wince](../crates/cargo-wince/src/main.rs) | Host `std` binary using filesystem and subprocess APIs. Validates package characters and presence of Cargo.toml, then drives release compilation. |
| [wince-macros](../crates/wince-macros/src/lib.rs) | Host proc macro using `proc_macro`. Appends a fixed exported `entry` and checks `main` by assigning it to `fn()`. |
| [wince-sys](../crates/wince-sys/src/lib.rs) | Target declarations in types, coredll, window, time, thread, sync, env and process. No wrapper ownership. |
| [wince-runtime](../crates/wince-runtime/src/lib.rs) | Target allocator, `bcmp` shim and panic handler. Depends on `wince-sys`. |
| [wince](../crates/wince/src/lib.rs) | Links the runtime, imports `alloc`, uses `wince-sys`, re-exports the macro, exposes nine top-level modules and two dialogs. |
| [examples](../examples) | Twelve library targets with `autobins = false` and `crate-type = ["staticlib"]`. All use `wince`. The time manifest also lists `wince-sys`, with no direct call in its current sources. |

### Build path and failure modes

1. [Dockerfile](../toolchain/Dockerfile) builds CE binutils, GCC C support, libgcc, mingwrt and w32api on Debian bookworm-slim. The final stage copies the cross bin and target tree, removes GCC drivers and installs Clang, LLD and LLVM 16. The application link command names neither libgcc nor a CRT startup object.
2. Rustup installs the pinned compiler, ARM Linux target, rust-src and rustfmt. `RUSTC_BOOTSTRAP=1` permits `-Z build-std=core,alloc,compiler_builtins`. Selected rlibs go to `WINCE_RUST_SYSROOT`. The Dockerfile checks existence, without enforcing exactly one matching rlib per crate or recording hashes.
3. [builtins.rs](../crates/cargo-wince/src/builtins.rs) separately copies compiler-builtins from rust-src, patches the copy, sets `kernel_user_helpers` and arch/compiler-builtins/unmangled-names cfgs, emits optimized static ARM assembly and builds one COFF archive member. The original sysroot rlib is distinct from this patched link archive. Inspect the final link whenever LTO or helper resolution changes.
4. The CLI sets its own `RUSTFLAGS`, selects `--lib --release` even if the caller omits `--release`, embeds bitcode and asks Cargo for assembly and link output. Fat LTO and one codegen unit bring reachable code into `program.s`. The CE link consumes the converted assembly object directly. Native libraries and Cargo linker arguments from dependencies do not automatically reach this link.
5. [asm.rs](../crates/cargo-wince/src/asm.rs) drops EABI, unwind, CFI and other directives, skips handler/debug/note data, maps text, writable data, BSS and read-only sections, and rejects unknown `.section` names. It passes many other lines through. For builtins it preserves separate `.text$…` sections, changes weak symbols to globals and swaps operands of one exact `muls` spelling. Section merging can reduce garbage collection granularity. Weak-to-global changes conflict resolution. Unsupported directive variants may escape the checks. In host probes, `.section .tdata.x` failed as expected, but `.pushsection .foo` and `.popsection` passed through and the prefix match mapped `.section .textual` to text. Add fixtures for nested sections, exact directive boundaries, quoted names and symbol collisions before expanding accepted syntax.
6. CE `as -march=armv5te` assembles `program-wince.s`. Only builtins use `--fatal-warnings`. CE `ld --entry entry --gc-sections` links `program.obj` with `-lcompiler_builtins -lcoredll`. The unstripped `program.exe` stays under `target/wince/build/<package>/`. Strip writes `target/wince/bin/<package>.exe`. There is no link map, resource step, relocation validation or post-link import policy.

All three Rust code producers request `-C llvm-args=--arm-assume-misaligned-load-store` and `-C target-feature=+strict-align`. Their names alone cannot prove safe access. The target still advertises Linux, GNU, Unix, little-endian ARM, EABI and 32-bit pointers. Dependencies can select Linux syscalls, TLS, unsupported assembly or native-link assumptions. A crate using only `core` or `alloc` still needs target and link review.

### Reproducibility and CI

- Docker defaults include `ce-2.33.1`, `ce-9.2.0`, `master` and `wip` refs. Shallow clones, a mutable base tag, live apt repositories, the rustup installer and action major tags are external inputs. The workspace lockfile covers none of these. No root rust-toolchain file forces the host compiler. Record exact commits, base digest, package versions, flags, tool versions, sysroot and archive hashes before comparing releases. Preserve Rust 1.100.1.
- The archive uses `ar rcs`. Two rebuilds produced equal-size 184,043-byte members with differing archive timestamps. Compare extracted members and PE sections separately. Check deterministic archiver support before promising byte-identical builds.
- [Makefile](../Makefile) builds `rust-wince-sdk:dev`, optionally without cache. `make shell` reuses a fixed container name, including its original image and mount even across checkouts. `make clean` force-removes that container. An image rebuild alone cannot refresh it. The CLI checks only for a manifest and uses paths relative to the current directory. Identical concurrent package builds and simultaneous archive rebuilds share paths. Failed builds can leave old executables behind.
- [.dockerignore](../.dockerignore) restricts inputs to toolchain support and the CLI. SDK and examples enter through a workspace mount. [.gitignore](../.gitignore) excludes local emulator state, generated binaries and build trees. Attributes normalize text and mark binaries. The editor and rustfmt settings agree on LF and four spaces for Rust.
- [CI](../.github/workflows/ci.yml) runs on main pushes, pull requests and manual dispatch with read-only contents, cancellation by ref and a 90-minute job limit. It initializes a SHA-256 Git repository, fetches the triggering ref, checks out the SHA, then uses Buildx with GHA caching on ubuntu-latest. The local repository also uses SHA-256. A moved shallow ref can leave the requested SHA unavailable. Validate the checkout on the actual service.
- CI formats, parses package names with sed, builds with the x86-64 host linker setting, checks nonempty output and uploads EXEs for seven days. It does not enforce a locked application build, test the converter, inspect PE properties, run CE applications or publish an SDK release. A separate clean build, replayable manifest and a targeted host test job would give independent signals. Keep ROMs, device state and application data out of artifacts.

## ARM and Windows CE boundaries

### A1. Atomic operations and intrinsics

[atomics.rs](../crates/cargo-wince/src/atomics.rs) finds a function and a comment in `library/compiler-builtins/compiler-builtins/src/sync/arm_linux.rs` and checks for `0xffff0fc0` and `0xffff0fa0`. It replaces that range with a comparison against the prior value returned by `InterlockedCompareExchange(ptr, new, old)` and a barrier implemented as `InterlockedExchange` on a local aligned word. Markers catch some source drift. They do not check the callers or the memory contract of the new functions.

**Observed.** Compiling small `no_std` functions on `AtomicU32` using the custom sysroot, release optimization, static relocation and the two alignment flags produced the following calls. The archive was inspected with `arm-wince-mingw32ce-objdump -dr`. The [atomic example](../examples/atomic/src/main.rs) also emitted the zero/zero comparison for its sequentially consistent load.

| Rust operation | Call observed | Important path |
| --- | --- | --- |
| `load(Acquire)` and `load(SeqCst)` | `__sync_val_compare_and_swap_4(ptr, 0, 0)` | Both probes return immediately after the call. A nonzero word takes the mismatch path. |
| `compare_exchange(1, 2, AcqRel, Acquire)` returning the old word on either outcome | `__sync_val_compare_and_swap_4(ptr, 1, 2)` | A failed comparison also needs acquire semantics. |
| `store(1, Release)` | `__sync_lock_test_and_set_4` | Check release guarantees of the successful read-modify-write path. |
| `fence(SeqCst)` | `__sync_synchronize` | The helper exchanges a stack word via COREDLL. Check ordering of unrelated addresses. |

In the 32-bit CAS body, `ldr` at offset `0x10` reads the word, `cmp` compares it and `bne` at `0x18` jumps to the return at `0x38` on mismatch. The call relocation for `InterlockedCompareExchange` is at `0x28`. There is no explicit fence along the early return. The pinned source uses a relaxed load for this check. A load that observes the Once state COMPLETE (2) can therefore bypass the interlocked call. Checking only the imported functions would miss it.

This path is present in the generated `sync-wince` program. In the `test_once_lock` worker trampoline, the compiler sets r1 and r2 to zero, calls the CAS helper, compares r0 with 2 and proceeds to a payload load without another barrier. For comparison, the inspected `__sync_lock_test_and_set_4` body retries interlocked CAS until success. Recheck both the caller and helper after any toolchain change.

```sh
d=target/wince/build/sync-wince
lib=/opt/wince/arm-wince-mingw32ce/lib/libcompiler_builtins.a
grep -n -B4 -A6 '__sync_val_compare_and_swap_4' "$d/program.s"
arm-wince-mingw32ce-objdump -dr "$lib" | grep -A24 '___sync_val_compare_and_swap_4>:'
```

**Risk.** Atomicity of one word does not establish ordering of other memory. In particular, `OnceLock::get` exposes a reference to previously uninitialized storage after an acquire observation. An inadequate publication guarantee can invalidate that unsafe invariant. `Arc`, `Weak`, thread packets and the channel implementation also rely on atomic ordering. This is an unresolved target contract, with no demonstrated stale read on a device. Establish what the supported uniprocessor, compiler and scheduler guarantee, including context switches. Do not extrapolate to SMP.

The [LLVM atomic lowering reference](https://llvm.org/docs/Atomics.html#libcalls-sync) distinguishes libcalls from similarly named source builtins. The [CE 5.0 exchange reference](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms933771%28v%3Dmsdn.10%29) describes alignment and cache restrictions. Neither that reference nor the [CE comparison description](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms933769%28v%3Dmsdn.10%29) establishes the required ordering for every path on this ARM ROM. Obtain platform evidence for the actual COREDLL implementation. A passing stress run alone cannot prove a memory model.

The intermediate target advertises 8-, 16-, 32-bit and pointer atomics. The pinned helper aligns subword accesses down to a word, extracts and merges a lane, and retries whole-word CAS on contention. Verify naturally aligned byte and halfword slots, unrelated adjacent writes, edge-of-allocation storage, sign extension, wraparound, swap, failed CAS, release/acquire publication and sequentially consistent store/load pairs. Use normal cacheable memory. Check that the generated image contains no reachable Linux helpers. There is no advertised 64-bit atomic support.

The archive also exposes ARM EABI division, remainder, shift, multiply, memory, soft-float conversion and arithmetic symbols, and 128-bit division. Exercise signed and unsigned boundaries, high words, quotient/remainder return registers, overlapping moves, odd addresses, zero lengths, NaNs, infinities and time conversion. Use runtime inputs to prevent constant folding. Compare with pinned host reference vectors and retain disassembly of each exercised helper.

### A2. Calling conventions and alignment

The assembler changes object format. It supplies no ABI thunk. `extern "system"` is interpreted for the Rust target. The generated entry is `extern "C" fn() -> u32` and Rust also receives system callbacks in the thread trampoline and window procedure. Check both incoming and outgoing calls. [AAPCS32](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst) requires 8-byte stack alignment at public interfaces. Treat this as a Rust-side requirement pending comparison with the actual CE compiler and loader.

In the sampled hello entry the first prologue pushes nine words and subtracts 28 bytes, preserving incoming alignment after a 64-byte change. It does not repair an initially misaligned stack. The compiler uses r9. Check platform use of r9, saved registers, argument spill beyond r0–r3, ARM/Thumb interworking, stack on nested callbacks and 64-bit values. Include `CreateWindowExW` and `CreateProcessW` as many-argument calls. Use a vendor C reference for by-value aggregates and floating-point interfaces before adding them. Measure default thread stack limits and large stack frame behavior on real hardware.

### Layout and signature checks

The [binding files](../crates/wince-sys/src) use fixed widths, raw pointer handles, nullable system function pointers and `repr(C)` aggregates. The following **observed** checks used Clang 16 with `-target armv5te-unknown-linux-gnueabi -fshort-wchar -D_WIN32_WCE=0x502 -D_WIN32 -D__MINGW32__ -DARM -DUNICODE`, the image's `windows.h` and C static assertions. Rust used target `size_of`, `align_of` and `offset_of!` const assertions against the compiled `wince-sys` rlib. Values are bytes.

| Type | Size / alignment | Checked offsets or existing safeguards |
| --- | --- | --- |
| `WCHAR`, `HANDLE` | 2 / 2, 4 / 4 | Unsigned 16-bit code unit and 32-bit opaque pointer. |
| `FILETIME`, `SYSTEMTIME` | 8 / 4, 16 / 2 | Two DWORDs and eight WORDs respectively. Existing size check on SYSTEMTIME. |
| `LARGE_INTEGER` | 8 / 8 | Union of two words and signed 64-bit counter. Existing size check only. |
| `WIN32_FIND_DATAW` | 560 / 4 | `dwOID` 36, `cFileName` 40 with 260 units. CE layout has no desktop alternate-name tail. |
| `CRITICAL_SECTION` | 20 / 4 | `hCrit` 8. Five-word CE definition. Existing size and alignment checks. |
| `PROCESS_INFORMATION` | 16 / 4 | `dwProcessId` 8. Existing size and alignment checks. |
| `POINT`, `RECT` | 8 / 4, 16 / 4 | Existing size checks. |
| `MSG` | 28 / 4 | `pt` 20. Existing size check. |
| `WNDCLASSW` | 40 / 4 | `lpfnWndProc` 4, `lpszClassName` 36. Existing size check. |

These are checks against open-source w32api, not independent vendor confirmation. Retain the missing offset and alignment assertions in a future test suite. In particular an undersized critical section or find buffer would expose safe Rust to OS writes beyond the allocation.

Signature review against `winbase.h`, `winuser.h`, `wingdi.h` and `kfuncs.h` found no obvious width or argument-count mismatch for current 32-bit usage. The 68 names exclude Rust event wrappers, runtime `memcmp` and the patched interlocked imports. Key caveats follow.

- `BOOL` is signed 32-bit. `GetMessageW` must distinguish negative, zero and positive results. `WPARAM` is unsigned pointer-sized, `LPARAM` and `LRESULT` signed pointer-sized. `DispatchMessageW` returns LONG in these headers. `HeapAlloc` takes DWORD bytes, mapped to `usize` here. These equivalences are target-specific.
- Security, startup and overlapped structure pointers are erased to void pointers. Current uses pass null. Require typed definitions and lifetime checks before enabling non-null uses. `CreateProcessW` receives a writable command line and a separate immutable program name.
- `SetEvent`, `ResetEvent` and `PulseEvent` wrap `EventModify` with 3, 2 and 1, matching `kfuncs.h`. The condition variable uses set on an auto-reset event. Header inlines need separate review. For example, CE `ExitProcess` and `GetCurrentProcess` appear inline in these headers and were absent as text imports. `TerminateProcess` and `ExitThread` are present. Do not assume a desktop exit import or substitute thread exit for process exit.
- Inspect actual ROM exports and failure sentinels. An import library permits linking functions that a particular OEM image may omit. Adding one unconditional import to a single test executable can prevent every test from starting.

## Runtime and SDK review

Source paths in this section are relative to [crates/wince/src](../crates/wince/src) unless linked separately. The review covers the unsafe implementations, FFI call sites and shared-state transitions. The invariants below require target validation.

### Entry, allocation and panic

- [Entry macro](../crates/wince-macros/src/lib.rs) rejects attribute arguments and appends a symbol that calls a function named `main`. It does not parse the annotated item's name or signature. Wrong names, duplicate entries and arguments need compile-failure tests. There is no Rust standard startup, exit-code mapping, unwinding or argument setup here.
- [Allocator](../crates/wince-runtime/src/allocator.rs) raises alignment to at least word alignment, adds checked padding and a pointer header, obtains the process heap and stores the original pointer immediately before the aligned payload. The padding covers `align - 1` and the header is word-aligned on ARM32. Overflow and allocation failure return null. Verify `align_offset` is representable before pointer addition for every supported layout, the entire padded allocation fits target pointer rules, and the same valid heap is used to free the original pointer. `HeapFree` failure is ignored. Zeroing and reallocation use trait defaults. Test over-alignment, moving realloc, allocation pressure, cross-thread frees and failure behavior without allocating inside diagnostics.
- [Memory shim](../crates/wince-runtime/src/memory.rs) implements `bcmp` by forwarding to `memcmp`. This relies on callers testing zero versus nonzero. Confirm the final imports and calling convention for large, unaligned and overlapping memory operations.
- [Panic handler](../crates/wince-runtime/src/panic.rs) discards `PanicInfo` and repeatedly calls `Sleep(1000)`. Abort profiles suppress unwinding. A panic retains guards and can leave an initializer running, block join or keep the process alive. Allocation failure behavior needs its own probe. Design a minimal nonallocating panic path that tolerates reentry, blocked I/O and a panic on a worker. Make failure reporting best effort and keep supervision outside the child.

### Threads, locks and channels

| Source | Invariant and useful behavior | Failure modes and next tests |
| --- | --- | --- |
| [thread/spawn.rs](../crates/wince/src/thread/spawn.rs) | Box transfers the closure and an Arc to the trampoline. Failure reconstructs the Box after capturing last error. Worker writes `UnsafeCell<Option<T>>` once. Joining consumes the handle and takes the result after a signaled wait. Drop closes the handle and permits detachment. | Unsafe `Sync` for the packet and `Send/Sync` for the join handle rely on native wait publishing all writes, plus correct Arc ordering. Prove that edge or add explicit publication. Test large non-Copy results, failing spawn, detached drop, join failure and exactly-once destruction. No worker panic payload or cancellation. |
| [sync/mutex.rs](../crates/wince/src/sync/mutex.rs) | Box keeps the initialized critical section at a stable address. The protected `locked` flag unwinds one native recursive acquisition and returns `WouldBlock` before creating another mutable guard. `Mutex<T>` is Send and Sync for Send T. Guard is non-Send and Sync for Sync T. | Assumes successful initialization and recursive CE behavior. Forgotten guards can leave the lock unusable. Drop deliberately leaks locked raw storage instead of deleting a live critical section. Exercise contention, recursion, movement after initialization and forgotten guard cleanup. |
| [sync/condvar.rs](../crates/wince/src/sync/condvar.rs) | Enqueues an Arc-owned event under a waiter lock before releasing the caller guard. Notify signals then removes. Wait removes by identity before reacquiring the caller lock. Timeout is reported only if the event remained queued. | A notify can win after native timeout but before queue cleanup. Recheck predicates under the mutex. Wait errors can consume the guard. Per-wait handles, vector scans and shifting can be costly. Test failed event creation, partial notify-all, signal-before-wait and deadline races. |
| [sync/rwlock.rs](../crates/wince/src/sync/rwlock.rs) | State mutex protects readers, waiting writers and exclusive ownership. A queued writer excludes new readers. Failed writer waits decrement the pending count and notify. Both guards are non-Send. | Recursive read behind a waiting writer can deadlock. Writers can starve readers. Drop paths expect successful locking and notification. Test guard leaks, contention, wake failures and progress under sustained writer traffic. |
| [sync/once.rs](../crates/wince/src/sync/once.rs) and [once_lock.rs](../crates/wince/src/sync/once_lock.rs) | Acquire state check, CAS to RUNNING, initialization, release store to COMPLETE. `MaybeUninit` is exposed only after completion. Exclusive take resets the flag. Drop checks completion before destroying the value. | A1 is directly relevant. Waiting callers poll every millisecond. Recursive initialization or panic can leave RUNNING indefinitely. Test concurrent set/get, reinitialization, drop counts and a non-atomic payload with a checksum. |
| [sync/mpsc](../crates/wince/src/sync/mpsc) | One state mutex, ready/space condition variables, counted senders, non-Sync receiver. Queued values drain before disconnect. Receiver drop takes the queue and destroys it outside the lock. Bounded send waits for space. | Unbounded growth can exhaust memory. Many lock, wait and notify failures become panics, including in Drop. Test last-sender races, drop callbacks, capacity one, backpressure, wake failures, FIFO per producer and resource use under load. |
| [rendezvous.rs](../crates/wince/src/sync/mpsc/rendezvous.rs) | Blocking send owns a busy slot until acknowledgement or receiver loss. `try_send` requires a waiting receiver and an idle empty slot. Receive takes a message before checking timeout or disconnect. | Verify acknowledgement belongs to the correct producer, including disconnect after take and timeout before relock. A failed send must return the original value exactly once. Existing race tests sample schedules. No lost handoff was established here. |

`thread::sleep` rounds fractions up to milliseconds and splits waits below `INFINITE`. Zero duration skips the call, while `yield_now` uses `Sleep(0)`. Neither operation guarantees a particular scheduling order. Use state handshakes in tests wherever possible.

### Files, paths and I/O

- [OpenOptions](../crates/wince/src/fs/open_options.rs) checks access before creation flags and prioritizes `CREATE_NEW`. [File](../crates/wince/src/fs/file.rs) shares reads and writes, checks `INVALID_HANDLE_VALUE` and uses synchronous calls. It converts `ERROR_HANDLE_EOF` to a zero read. Seek splits a signed offset, clears last error and disambiguates a valid low word of all ones. Test negative seeks, high-word support and offsets near 2 and 4 GiB where the volume permits.
- Append uses `seek(End(0))` followed by `WriteFile`. Two handles can seek to the same position before either writes. Even a single `write_all` can require several calls. `File::flush` succeeds without making a system call. `sync_all` calls `FlushFileBuffers`. Verify its support and durability on each volume. Close errors are ignored.
- [Metadata](../crates/wince/src/fs/metadata.rs) calls `FindFirstFileW` on the supplied path. Wildcards may yield a first match. Test roots, trailing separators and literal wildcard rejection. [Directory iteration](../crates/wince/src/fs/read_dir.rs) checks attributes then enumerates `*`, stores the first record and skips dot entries. Initial `ERROR_FILE_NOT_FOUND` produces an empty iterator, while `ERROR_NO_MORE_FILES` ends subsequent reads and becomes NotFound in metadata. Establish the initial empty-directory result per filesystem. Search handles use `FindClose`. Entries cache their metadata.
  The [first CERF run](compatibility.md#first-cerf-run-0345a8ef) observed initial `ERROR_NO_MORE_FILES` on an empty directory on the test volume. Directory iteration now handles that code as an empty search after verifying the directory. The [corrected runner](compatibility.md#verified-native-runs) passed the empty-directory and recursive cleanup cases on both tested profiles.
- [Operations](../crates/wince/src/fs/operations.rs) delegate rename to `MoveFileW` and overwrite copy to `CopyFileW`. Copy reports a later destination size, which can change or fail after the copy succeeds. Verify rename-over-existing, cross-volume failures and attributes. Recursive creation tolerates an already existing directory after an attribute check. Recursive deletion rejects paths without a final name but does not enforce containment or handle concurrent tree replacement. Deep recursion retains directory handles and consumes stack. Avoid untrusted trees and shared test roots.
- [Path](../crates/wince/src/path/path.rs) transparently borrows `str`. [PathBuf](../crates/wince/src/path/path_buf.rs) owns a String. Both separators are recognized lexically, with no drive or UNC model. Forward slashes are not universally rewritten before CE calls. Absolute pushes replace the base. Raw text equality and hashing preserve redundant separators. Host comparison found `x//y` unequal to `x/y` and `x/.` without a final name. Pinned Linux std gave equality and a final name of `x`. These are lexical comparisons, independent of CE path acceptance.
- [Wide strings](../crates/wince/src/ffi) maintain exactly one final NUL through checked constructors and a transparent slice cast. Arbitrary nonzero units can include unpaired surrogates. Strict conversion rejects these. Lossy conversion is explicit. Paths, enumeration and process arguments cannot preserve every native name. Test limit lengths in code units, including surrogate pairs at buffer boundaries.
- [I/O](../crates/wince/src/io) retries Interrupted in exact and bulk operations and reports WriteZero. Read-to-end uses a 4 KiB stack buffer. Copy allocates 8 KiB. String and line reads stage bytes and only append after full success and validation. A later I/O error can discard a valid consumed prefix. Test partial errors, EOF and invalid data separately. Size unbounded reads against handheld memory.
- Buffered reader seeks compensate for unread bytes, including an overflow fallback with two seeks. Capacity zero permits direct reads but line reads can report EOF. Buffered writer drains only the written prefix on error and flushes pending bytes before seeking. Drop ignores drain errors. Explicitly flush before inspecting the inner file or reporting success. Error mapping conflates sharing violations with permissions, keeps unknown raw codes as Other and has no Interrupted OS mapping. Capture last error immediately, before calls to cleanup functions.

### Environment, process, clocks and UI

- [env](../crates/wince/src/env/mod.rs) uses zero-filled 260-unit buffers, rejects zero and lengths at or beyond capacity, and validates the terminator. Check exact-fit and truncated results for both functions. `raw_command_line` scans a borrowed OS pointer to NUL. Safety relies on readable, stable, terminated storage and no concurrent mutation. `args` always prepends `current_exe`. Verify what CE actually supplies for shell launch and self-spawn.
- [Command](../crates/wince/src/process/command.rs) rejects empty program names and NUL, quotes every argument, doubles backslashes before quotes and at the end, and passes a mutable UTF-16 vector. [Child](../crates/wince/src/process/child.rs) owns the returned process handle. The primary thread handle is closed if non-null. Process handle validity on success is assumed. Status is queried after a signaled wait, with no cache. Repeated waits depend on OS behavior. Unexpected wait results use last error indiscriminately. Drop closes without terminating. Raw handle fields also prevent automatic Send and Sync for Child, File and ReadDir.
- [Instant](../crates/wince/src/time/instant.rs) queries frequency and counter each time, asserts validity and uses a 128-bit intermediate for nanoseconds. Backward subtraction saturates. [SystemTime](../crates/wince/src/time/system_time.rs) converts UTC SYSTEMTIME through FILETIME with a 1601 origin and a 11,644,473,600-second Unix offset. Conversion units of 100 ns do not imply that much clock precision. Its Duration range can exceed the native clock range. Validate suspend/resume, backward wall time, QPC drift and conversion failures. A stalled counter can defeat a timeout loop.
- [message_box](../crates/wince/src/dialog.rs) returns zero for embedded NUL or a failed native call. [text_dialog](../crates/wince/src/text_dialog.rs) registers a fixed class, creates an edit control and button, routes OK/close to destruction, dispatches all thread messages and reposts quit. Partial creation returns to parent cleanup. Concurrent registration can fail, nested dispatch can reenter unrelated windows, and several destruction, registration cleanup and focus results are ignored. Borrowed system brush and stock font need distinct ownership from created windows. Test repeated open/close, quit propagation, tiny screens, orientation, focus and low-resource failure before extracting a toolkit.

## API inventory

**Stage 3.1 update.** The paths, I/O and filesystem rows below reflect the
expanded SDK. The findings above describe the original audit. Keep their
evidence separate from the [current build and case coverage](compatibility.md#stage-31-io-files-and-paths).
The [machine-readable inventory](../tests/inventory.json) retains the original
audit codes and links the successful Stage 3.1 journals for both profiles.

**Baseline.** Compared the SDK exports, methods and implementations to the stable surfaces in the installed Rust **1.100.1** `rust-src`. Start at `$(rustc --print sysroot)/lib/rustlib/src/rust/library` in the SDK. Review `std/src/{lib,env,fs,path,process,time}.rs`, `std/src/{ffi,io,thread,sync,net,os}` and the re-exports in `core/src` and `alloc/src`. In this pin much I/O code lives under `core/src/io` and `alloc/src/io`. Their direct module exports are unstable even where the `std::io` re-export is stable. Compare stability attributes and actual signatures before scheduling work.

The unit is a public API family, with method groups separated where readiness differs. This covers the application-facing modules and relevant std gaps. It does not enumerate every inherited trait, primitive, deprecated alias or unstable compiler interface. Names below omit the `wince::` or `std::` prefix where clear.

| Status | Meaning |
| --- | --- |
| **Implemented** | Available for the stated scope, including direct core/alloc facilities where specified. |
| **Partially implemented** | A counterpart exists with missing methods, changed types or materially different behavior. |
| **Missing** | No SDK counterpart for a relevant capability. |
| **Platform-limited** | Semantics depend on CE facilities, ROM or storage capabilities, or on the supported data model. Availability is stated per row. |
| **Unsupported** | Current runtime or build model cannot offer the requested behavior. |
| **Not applicable** | No std analogue, an unrelated target extension, or outside this stable compatibility baseline. |

**Verification is separate.** S = source review only. B = relevant example built and linked, without evidence for every listed method. H = selected host behavior observed. A = additional assembly, symbol or layout evidence. A dash means no implementation exercised. These codes describe build and audit evidence. The inventory JSON records native verification for the linked case IDs. Presence in a compiled crate does not show that LTO retained a particular method.

### Foundation, FFI and paths

| API family | Status | Available behavior and gaps | Evidence |
| --- | --- | --- | --- |
| Core language and portable utilities | Implemented | Use `core` directly for primitives, traits, cells, error, fmt, iterators, slices, strings, futures, tasks and other portable facilities. No std prelude injection. | B |
| Heap and portable collections | Implemented | Use `extern crate alloc` for Box, Rc, Vec, String, Cow, VecDeque, BTreeMap/Set, linked list, heap and formatting. Global process heap supplied. | B |
| Hash collections and OS services | Missing | No std HashMap, HashSet, RandomState or general OS entropy service in the SDK. Core hashing traits remain available. | — |
| `ffi::CStr`, `CString` and C types | Implemented | Available through `core::ffi` and `alloc::ffi` for byte strings. CE wide APIs need separate conversions. | S |
| `ffi::OsStr`, `OsString`, Windows wide extensions | Partially implemented | Borrowed and owned WTF-8 with inherent from_wide and encode_wide, strict/lossy Unicode views, fallible ownership conversion, growth and capacity controls. Interior NUL accepted until the C boundary. | B H |
| `WideCStr`, `WideCString` | Not applicable | Implemented CE extensions. Borrow with `from_slice_with_nul` or `from_slice_until_nul`. Own via `new`, `from_vec` or `from_vec_with_nul`. Slice, pointer, length, emptiness, strict/lossy strings, ownership conversion, AsRef and Deref supported. | B |
| `path` separators, `Path` | Partially implemented | CE root, two separators, lossless OS strings, components, iter, ancestors, starts/ends with, strip/trim prefix, parent, join, name/stem/prefix/extension and builders. Raw spelling equality and legacy UTF-8 name accessors retained. | B H |
| `PathBuf` | Partially implemented | Path editing, name and extension replacement/addition, push/pop, reserve/shrink, iteration, collection and OS string conversions. Legacy into_string requires Unicode. | B H |
| Path filesystem queries | Partially implemented | exists, try_exists, is_file, is_dir, metadata and read_dir. Boolean helpers hide errors. No canonicalization or links. | B |
| Desktop drive letters, UNC prefixes, lossless path round trips | Platform-limited | Leading slash or backslash denotes one CE root. No desktop namespace parser. Native names round-trip through OS strings. Volume acceptance varies. | B H |

### I/O and filesystem

| API family | Status | Available behavior and gaps | Evidence |
| --- | --- | --- | --- |
| `io::Result`, `Error`, `ErrorKind` | Partially implemented | Copyable kind and optional raw i32, last_os_error, from_raw_os_error, raw_os_error, kind, From kind, Display and Error. Includes Unsupported for unavailable timestamps. No custom payloads. | B H |
| `Read` | Partially implemented | Scalar and vectored reads, exact, to end/string, bytes, chain, take, by_ref, slices and mutable references. | B H |
| `Write` | Partially implemented | Scalar and vectored writes, write_all, write_fmt, flush, by_ref, Vec, slices and mutable references. | B H |
| `Seek` and `SeekFrom` | Implemented | Start, End, Current, seek, seek_relative, rewind and stream_position. | B H |
| `BufRead`, `Lines` | Implemented | fill_buf, consume, read_until, skip_until, read_line, split and lines with CRLF handling. | B H |
| `BufReader` | Implemented | Construction, getters, into_inner, buffer, capacity, scalar/vectored reads, BufRead, position adjustment and in-buffer relative seek. | B H |
| `BufWriter` | Implemented | Construction, buffer, capacity, getters, Write, Seek, best-effort drop, into_inner with IntoInnerError, into_parts and WriterPanicked. | B H |
| `io::copy` | Implemented | Buffered transfer returning u64, without implicit final flush. | B |
| Other I/O conveniences | Implemented | read_to_string, Cursor for growable and fixed buffers, LineWriter, empty, repeat, sink, IoSlice and IoSliceMut with advancement, io::prelude. CE files use scalar fallback. | B H |
| Standard streams and pipes | Platform-limited | No stdin/out/err, locks, terminal detection, print macros backed by stdio or anonymous pipe API. Investigate image facilities before promising inheritance or redirection. | — |
| `fs::read/read_to_string/write` | Implemented | Whole-file helpers, strict UTF-8 and create/truncate semantics. No durability guarantee. | B |
| `File` | Partially implemented | open/create/create_new/options, sync_all and sync_data, resizing with seek restoration, handle metadata and time setters, try_clone shares ownership of the original CE handle. Owned and shared-reference I/O. No handle permission setter or locking. | B A |
| `OpenOptions` | Partially implemented | Read/write/append, truncate and creation flags plus CE share_mode. Append uses separate seek and write calls. | B |
| `Metadata`, `metadata` | Partially implemented | Length, file/directory type, read-only permissions, created/accessed/modified with Unsupported for zero FILETIME. Path, handle and directory records. | B A |
| `read_dir`, `ReadDir`, `DirEntry` | Partially implemented | Fallible search, lossless OsString names, cached metadata and file_type. Directory patterns are internal only. | B |
| Directory and file mutation | Implemented | Creation, iterative removal, file removal and recursive directory creation. Reject parent traversal on tree removal. Partial changes possible on errors. | B |
| `copy` and `rename` | Platform-limited | Both implemented. Overwriting copy uses native flag and re-stat. Rename replacement and volume behavior require target checks. | B |
| Other filesystem operations | Partially implemented | exists, DirBuilder, FileTimes, set_times for writable files and set_permissions for read-only attributes. No canonicalization. | B A |
| Links, full permissions, file locking | Platform-limited | No hard link, read_link, symlink_metadata, no-follow policy or lock/unlock API. Check filesystem support individually. Read-only attribute is a narrower facility. | — |

### Time, concurrency and synchronization

The following rows describe the audited baseline. See the [Stage 3.2
follow-up](compatibility.md#stage-32-threads-synchronization-and-tls) for
the worker alignment thunk, scoped joining, CE TLS, lock ownership and
publication changes. See the native verification follow-up for the exercised paths and remaining ABI and ordering questions.

| API family | Status | Available behavior and gaps | Evidence |
| --- | --- | --- | --- |
| `time::Duration` | Implemented | Direct core re-export. | B |
| `Instant` | Implemented | `now/elapsed`, duration_since, checked and saturating duration differences, checked add/subtract and arithmetic operators. QPC failure panics. | B A |
| `SystemTime`, `UNIX_EPOCH`, `SystemTimeError` | Implemented | Module and associated epoch, now, elapsed, fallible differences, checked arithmetic, operators and error duration. Native range and clock precision differ. | B A |
| `thread::sleep/yield_now` | Implemented | Millisecond native waits and yield. | B |
| `spawn`, `JoinHandle` | Partially implemented | Send + static work and result, `try_spawn` extension, spawn, join, detach on drop. Join returns `io::Result<T>`. Missing `is_finished`, thread accessor and panic transport. | B A |
| Other thread APIs | Missing | Builder, name, stack size, current Thread and ThreadId, scope, scoped handles, park/unpark, available parallelism and thread-local storage support. | — |
| `sync::atomic` | Platform-limited | Use `core::sync::atomic` directly. No wince atomic re-export. Available widths and A1 caveat above. | B A |
| `sync::Arc/Weak` | Implemented | Direct alloc re-exports. Correctness still depends on A1. | B A |
| `Mutex`, `MutexGuard` | Partially implemented | `new/lock/try_lock/get_mut` and RAII guard. Uses I/O errors, no const construction, `into_inner` or poisoning. Recursion returns WouldBlock. | B A |
| `Condvar`, `WaitTimeoutResult` | Partially implemented | `new`, Default, wait, wait_while, wait_timeout, wait_timeout_while, notify_one/all and timed_out. Notify is fallible. Wait returns I/O errors. No const constructor. | B |
| `RwLock` and guards | Partially implemented | `new/read/write/try_read/try_write/get_mut`. Writer preference, no const constructor, `into_inner`, poisoning or `RwLockWriteGuard::downgrade`. | B |
| `Once` | Partially implemented | Const new, Default, `call_once` and `is_completed`. No `wait/wait_force/call_once_force/is_poisoned` or `OnceState`. | B A |
| `OnceLock` | Partially implemented | Const new, Default, `get/get_mut/get_or_init/set/take/into_inner` and Drop. Missing `wait` and std trait conveniences such as Clone for cloneable values. | B |
| `Barrier`, `BarrierWaitResult`, `LazyLock` | Missing | No counterparts. | — |
| `mpsc` | Implemented | Core stable channel operations. `channel/sync_channel`, cloneable senders, send, bounded try_send, recv, try_recv, recv_timeout, iter, try_iter, owned and borrowed iteration, send/receive error families. Includes capacity zero. Native resource failures can panic. | B |
| `mpsc::Receiver::recv_deadline` | Not applicable | SDK extension implemented via a relative timeout. Pinned std marks this API unstable. Recomputing start after conversion can extend a deadline. | S |
| Poison recovery and unwind payloads | Unsupported | No LockResult/PoisonError recovery, catch_unwind or worker panic propagation in the current runtime. | S |

### Environment, process and platform facilities

| API family | Status | Available behavior and gaps | Evidence |
| --- | --- | --- | --- |
| `env::current_exe/temp_dir` | Partially implemented | Both return `io::Result<PathBuf>`. Std temp_dir returns a PathBuf directly. Fixed length, strict UTF-16 decoding. | B |
| `env::args` | Partially implemented | Fallible eagerly allocated vector iterator, synthetic argv[0], plus `raw_command_line` extension. No `args_os` or std Args types. | B H |
| Other environment APIs | Platform-limited | No current_dir/set_current_dir, variables, home directory, join_paths/split_paths or CE platform constants. Establish OS semantics before emulating desktop behavior. | — |
| `process::Command` | Partially implemented | `new/arg/args/spawn/status` with path and UTF-8 arguments. No get_program/get_args, environment, working directory, stdio configuration or output. | B H A |
| `Child`, `ExitStatus` | Partially implemented | `id/wait/try_wait`, `success/code`. Code always Some with DWORD cast to i32. No kill, wait_with_output or stdio handles. No bounded wait extension. | B A |
| Process lifecycle | Missing | Free process ID, explicit process exit/abort API, ExitCode and Termination support. Raw `TerminateProcess` alone does not provide these contracts. | — |
| `Output`, `Stdio` and pipe-backed child streams | Platform-limited | No capture. Requires an OS transport and explicit inheritance rules. Prefer files for the initial runner. | — |
| `net` | Missing | No socket layer, DNS, ToSocketAddrs, TcpListener, TcpStream, UdpSocket or incoming iterator. Portable address parsing and address types exist in `core::net`. Verify Winsock availability separately. | — |
| `os::windows` handle and platform extensions | Missing | Raw aliases in `wince-sys`, no BorrowedHandle, OwnedHandle, raw conversions or extension traits with CE ownership contracts. | S |
| std runtime, unwind, backtrace and libtest | Unsupported | No full `std` link, normal std startup, panic hooks and recovery, stack unwinding, backtrace capture or CE Rust test harness. | S |
| Other target extensions and unstable APIs | Not applicable | Unix descriptors, desktop-only namespaces, compiler internals, unstable std random, deadline, stream_len and experimental sync APIs are outside this baseline. Linux cfg does not make them CE functionality. | S |
| `#[wince::main]`, `message_box` and `text_dialog` | Not applicable | Implemented CE-specific entry and dialogs. No std equivalent. No general application, resources, controls or layout framework yet. | B A |

Version-sensitive examples include stable `OnceLock::wait` (1.86), anonymous pipes (1.87), file locks (1.89), `file_prefix` and `add_extension` (1.91), write-guard downgrade (1.92), `Path::is_empty` (1.98), `fs::set_times` (1.99) and `Path::trim_prefix` (1.100). These are comparison points, not a requirement to reproduce all of std. Track API presence, signature compatibility, behavior and runtime evidence independently when changing a row.

## Examples and verification

All sizes below were observed after stripping in the rebuilt-archive pass. The scenario column describes source intent only. “Pending” means there is no audit-run result for that platform. Historical claims are scoped below.

| Example | Bytes | Scenario in source | Important next regression | CERF / device |
| --- | ---: | --- | --- | --- |
| [hello](../examples/hello/src/main.rs) | 3,584 | Entry and message box | Loader, return code, repeated launch | Pending / pending |
| [dialog](../examples/dialog/src/main.rs) | 14,848 | Long Unicode text and second dialog | Close, quit, reentry and resource cleanup | Pending / pending |
| [ffi](../examples/ffi/src/main.rs) | 8,704 | NUL, surrogates, pointers and conversions | Boundary units and malformed native buffers | Pending / pending |
| [path](../examples/path/src/main.rs) | 11,264 | Storage-card path decomposition and push/pop | Root, redundant separators, dots, absolute replacement | Pending / pending |
| [fs](../examples/fs/src/main.rs) | 37,888 | Unicode, overwrite copy, nested directories, enumeration and removal | Isolated root, append contention, empty listing and sharing errors | Pending / pending |
| [io](../examples/io/src/main.rs) | 36,864 | Buffered reads, lines, copy, seek, partial errors and zero capacity | Device short writes, failed sync, memory pressure | Pending / pending |
| [time](../examples/time/src/main.rs) | 23,040 | Sleep, arithmetic, wall time and epoch | Frequency failure, clock change and suspend | Pending / pending |
| [atomic](../examples/atomic/src/main.rs) | 4,608 | Single-thread usize operations, fence, Arc and Weak | Failed CAS ordering, subword lanes, publication | Pending / pending |
| [thread](../examples/thread/src/main.rs) | 11,264 | Join, detach, atomic counts and yield | Creation failure, teardown and visibility of non-atomic payloads | Pending / pending |
| [sync](../examples/sync/src/main.rs) | 77,312 | Lock contention, condition deadlines, once, channel modes and timed races | Failure injection, repeated schedules and handle budgets | Pending / pending |
| [env](../examples/env/src/main.rs) | 25,088 | Includes parser source directly, displays executable, temp, raw and parsed arguments | Verify actual argv independently of the parser | Pending / pending |
| [process](../examples/process/src/main.rs) | 23,552 | Launches env example, invalid input, polling and repeated waits | Headless self-spawn, nonzero exit, timeout and reap | Pending / pending |

**Reported history.** The README at the audited revision reports iPAQ execution of native threads, atomic operations, synchronization and concurrent messaging. It separately reports bounded and rendezvous emulator scenarios including blocking, disconnects, timeouts and races, with hardware verification pending for those modes. No versioned per-case evidence in the tracked tree identifies the exact binaries, ROM builds or repetitions. Preserve these as historical observations without promoting any individual case to a current pass.

Examples and three target crates disable library tests and benchmarks. There are no tracked Rust test cases using `#[test]`. Assertions can sleep forever. Several examples display errors and return normally. The process example expects an interactive `\Storage Card\env-wince.exe`, assumes the child is initially running and displays arguments without comparing the received vector in the parent. Its first wait error can be followed by a second successful wait and a success message. The final string also contains literal escaped newlines. The sync example runs many scenarios serially with timing assumptions. A blocked early case hides every later result.

**Storage hazard.** The fs example tolerates an existing `\rust-wince-test` and recursively removes its `nested` subtree. I/O writes `\rust-wince-io-test.txt` and `\rust-wince-io-copy.txt`. Run these only in a controlled environment with disposable contents. Do not treat their cleanup as a safe supervisor reset.

### Emulator infrastructure

[Emulator setup](emulator.md) describes Windows Mobile 6 Professional, Device Emulator 2008 VGA, PXA270, 128 MB, 480 × 640 and guest additions disabled. The physical reference is Windows Mobile 6 Classic on PXA310. [ROM instructions](rom-images.md) identify `PPC_USA_GSM_VGA_VR.BIN` and the separate proprietary download. The availability of the linked installers was not tested.

The Makefile does not fetch or pin CERF. Supply its checkout at `target/emulator/cerf`. Build exports vcpkg and cache paths and runs `build.py`. Install assumes `build/Release/macos-arm64`, checks the app executable and rsyncs into `.local/emulator/cerf` excluding logs, ce_apps, devices and cerf.json. Clean checks the installed binary then deletes the source checkout, vcpkg and caches. Launch uses macOS `open`. A local installation and card existed but the managed source tree was absent. There is no tracked unattended boot, file transfer, launch, result extraction or reset driver. The documented workflow uses a virtual card and File Explorer. Preserve user devices and cards during testing.

## Compatibility testing design

**Proposal only.** Use one native `staticlib` application built through the existing pipeline. The same EXE runs as supervisor or as one isolated case. Keep interactive demos available. Port their checks to headless functions in small groups once the protocol is proven.

### Prerequisites and trust boundary

1. Establish a minimal bootstrap path for startup, absolute executable path, argument transport, raw file writes, bounded native waits, termination and exit reporting. Verify it manually on both targets before using it as an oracle. Keep it independent of the high-level abstraction under test wherever possible.
2. Prove a second instance of the same PE starts, receives an exact case ID and can leave a unique result. Test an executable path with spaces. Verify known zero and nonzero DWORD exits, wait/poll agreement, and the behavior of a signaled process after a repeated wait. Capture raw bits before any signed conversion.
3. Define a noninteractive panic marker and explicit exit policy, including panic in a worker. Pre-open any required channel. Avoid allocating, locking or relying on normal Drop in a panic. Validate a nonreturning process termination path separately. Until then an assertion that sleeps is indistinguishable from another timeout without positive diagnostic evidence.
4. Establish a writable, private, per-run root, enough space, valid path lengths and reliable flush/close behavior. Use exclusive creation and short ASCII names. Keep the report outside the child scratch directory. A process boundary isolates address space, not filesystem changes, modal OS dialogs, spawned descendants or device-wide failures.
5. Check clock resolution and behavior across suspend. Prefer bounded OS waits on the process handle. Avoid depending solely on the SDK Instant under test. Arrange an external deadline for the whole run, with manual recovery initially. A supervisor cannot observe its own crash, blocked filesystem call or a frozen emulator.

### Registry and execution protocol

- Use an explicit static registry of stable ASCII IDs such as `io.buf_writer.partial_flush.v1`, function pointers, expected outcome, timeout in milliseconds, required capabilities and execution class. Enforce unique IDs, deterministic listing and selection. Persist the selected IDs, filters, seed, repeat count and registry revision. Keep IDs independent of ordering and Rust symbol mangling.
- Supervisor mode selects cases and runs one child at a time. Child mode requires an unambiguous marker, exactly one known ID, run token and attempt number. Reject malformed, duplicated or unknown child arguments without falling back to supervisor mode. Validate tokens before constructing paths. Avoid passing arbitrary paths or human-readable test data on the command line.
- Record and sync a start event **before** spawning. Launch the same absolute executable with a fresh attempt token. Close the returned primary-thread handle. The child records a ready marker, executes just one function, writes a bounded result to an exclusive attempt file, checks the write and sync, then exits. A missing ready marker distinguishes a startup problem from a known test entry.
- Keep the live process handle through wait, status read and cleanup. Bound startup and execution with a documented total budget. Recheck a timeout with a zero wait to resolve a concurrent exit. If still running, terminate only the owned child, then wait with a second finite deadline. Record wait, kill, exit and cleanup errors separately. Never issue an unbounded wait in a failure path. Stop the run if the child cannot be confirmed dead. Closing a handle alone does not stop it.
- Validate the child record's schema, ID, token, attempt and expected exit status. Only accept success when the complete matching record and termination agree. An explicit failed check is `fail`. A confirmed panic is `panic`. An unexpected exception with reliable OS evidence is `crash`. A missing result or unexplained exit is `abnormal_exit` or `protocol_error`, even with code zero. A deadline reached while live is `timeout`. Record `spawn_error`, `wait_error`, `cleanup_error`, `infrastructure_error` and capability `skip` separately. Preserve late evidence without turning a timeout into a pass.
- Run intentional crash, hang, panic and bad-report fixtures as supervisor self-checks with explicit expected outcomes. Do not mix them into application pass totals. Keep UI interaction and human observations in a separate suite. Disallow unmanaged descendants in routine tests. Process tests need explicit descendant accounting and cleanup.

### Incremental reporting and recovery

The supervisor exclusively owns a newly created UTF-8 JSONL file. Write one escaped, bounded object per LF-terminated line. Check `write_all`, then any buffering layer's `flush` and the underlying `sync_all` at each start and terminal event. Surface a sync failure, including lack of volume support. Stop scheduling if the journal is no longer trustworthy. A child never appends to this file.

Illustrative records only, using an invented run and example outcome.

```jsonl
{"v":1,"seq":1,"run":"sample","event":"run_start","platform":"cerf","revision":"example","rust":"1.100.1","seed":17}
{"v":1,"seq":2,"run":"sample","event":"start","id":"io.buf_writer.partial_flush.v1","attempt":1,"timeout_ms":5000}
{"v":1,"seq":3,"run":"sample","event":"finish","id":"io.buf_writer.partial_flush.v1","attempt":1,"outcome":"timeout","elapsed_ms":5001,"ready":true,"exit_u32":null,"cleanup":"confirmed"}
{"v":1,"seq":4,"run":"sample","event":"run_end","selected":1,"finished":1,"passed":0,"timeouts":1}
```

In real runs also capture the executable digest from the host, image ID, compiler/flags, device model and CPU, ROM version, emulator revision/configuration, storage class and harness version. Include phase, raw OS errors, exit value, bounded diagnostic, timing and cleanup fields where applicable. Use bounded integer time values and escape control characters, quote and backslash. A small fixed schema can be emitted without new dependencies. Validate reports with a host JSON parser.

On recovery preserve the original bytes. Parse complete lines, flag a torn tail, reject malformed interior records, duplicate terminal events, out-of-order sequences and mismatched attempts. Mark starts without a finish as incomplete. A missing run_end is an interrupted run. Reconcile against the planned selection so a missing case cannot disappear. Confirm no old child remains before retrying with a new token. Never erase a previous failure with a retry. Clean only known scratch entries owned by that attempt.

### Regression layers and acceptance

| Layer | Work | Evidence required |
| --- | --- | --- |
| Host | Test converter sections, skipped data, malformed patch anchors, helper rewrites, quote/parse, wide strings, lexical paths, error mapping and buffered I/O using pure fixtures. | Pinned compiler, actual case counts, expected std matches and documented CE differences. |
| Cross-build | Build every example and future test EXE. Check entry, ARM machine, subsystem, imports, helper definitions, target cfg, size changes and representative disassembly. | Toolchain manifest and per-artifact hashes. Keep unstripped artifacts for diagnosis. |
| CERF | Start with protocol self-tests, then deterministic SDK cases. Vary timing, handle pressure and producer counts. Use a disposable device/card and export reports after clean unmount. | Per-ID results, ROM, emulator build, configuration, seed and repeat counts. Include failures, skips and recovery. |
| HP iPAQ 214 | Run the same binary and selection, then alignment, clocks, sleep, storage and concurrency stress. Record power/suspend state and real storage type. | Separate physical journal with matching artifact ID. Require device evidence for ABI, runtime, atomics and milestone changes. |
| Manual UI | Reopen and close dialogs, scroll Unicode text, navigate focus, change orientation and exit with nested dispatch. | Human checklist tied to device, OS and binary, separate from automated totals. |

Compare only compatible manifests and group by platform, ROM, test ID and semantic version. Flag pass-to-fail, new timeouts, missing cases, skips, cleanup failures and rising resource counts. Track intermittent outcomes as a distribution over fixed seeds and repetitions. Use tolerances calibrated separately for the emulator and hardware. Keep raw journals and a derived comparison. A new baseline needs explained changes and review.

## Recommended sequence

| Order | Work package | Exit criterion |
| --- | --- | --- |
| 1 | Freeze evidence and resolve A1/A2. Record current build inputs, add converter and ABI fixtures, compare CE compiler calls, inspect all ordering paths and test allocator alignment. | Reproducible probes with reviewed guarantees or explicit restrictions. No unexplained unsafe publication or callback assumptions in the supported profile. |
| 2 | Establish the runtime and process contract. Specify panic, exit, child ownership, bounded wait/termination, boot arguments, clock and durable report writes. | Controlled self-spawn, success, failure, panic and hang can be distinguished and cleaned up without an operator dismissing dialogs. |
| 3 | Introduce the isolated runner as a separate task, then automate host and PE checks. | Self-tests catch false passes, missing results, timeout races, storage failure and interrupted journals. First comparable CERF and iPAQ reports. |
| 4 | Stabilize existing SDK modules. Prioritize event exhaustion, lock and channel publication, file isolation, append semantics, Unicode boundaries, seek, time and error taxonomy. | Each supported operation has a written contract, a stable regression ID and independent platform evidence or an explicit limitation. |
| 5 | Fill high-value std gaps. Start with I/O adapters and extraction, metadata and times, thread/child observability, wait APIs and ergonomic path/environment access. Plan sockets, timers and resources after CE capability probes. | Versioned API matrix, examples and documented deviations. Verify dependency and memory budgets before increasing scope. |
| 6 | Prepare SDK distribution and then a native UI toolkit. Capture image provenance and a repeatable installation. Separate thread-owned windows, borrowed resources, the message pump and callback state before controls and layout. | A clean SDK build reproduces the release checks. A small multi-window application closes, reopens and handles failed creation, focus, quit and resizing on both platforms. |
| Later | Evaluate a dedicated target, std port, broader devices and a host-native installation. | Compare against the same compatibility suite before replacing the current architecture. |

### Keeping future work reviewable

For each change, choose one inventory row and record the pinned std signature, intended CE behavior and failure contract. Identify the owning crate, any new unsafe invariant and the smallest regression that exercises it. Reuse an existing example or test ID where possible. Record build identity, host result, emulator result and device result separately. Mark an unavailable check pending with the reason. Keep changes to assembly translation, FFI and high-level behavior independently reviewable so a toolchain regression can be localized.

### Repository-specific skills

Two narrow workflows justify reusable skills. [ARM toolchain diagnosis](../.agents/skills/wince-arm-toolchain/SKILL.md) prevents testing a stale installed CLI or confusing sysroot code with the patched link archive. [CE FFI review](../.agents/skills/wince-ffi/SKILL.md) pairs header and import checks with layout, callback and ownership review. Both use repository-local SKILL.md files. General API planning is covered by the inventory and the roadmap. Emulator operation remains a short manual procedure in [emulator.md](emulator.md). Reconsider a dedicated testing skill when the protocol and transfer workflow are repeatable.

## Blockers, assumptions and open questions

**Verification blockers at the audited revision**

- No CE executable was run during this audit. The repository has no unattended CERF path, and the local installation uses separately managed device and storage state. The reference hardware was not available through this workflow. No emulator or physical result was inferred from existing binaries, logs or historical reports.
- The image contains third-party CE headers and an import library. Matching vendor compiler probes, actual ROM contracts and hardware ordering evidence remain outstanding.
- The existing local ARM64 image enabled offline checks. The Docker bootstrap, exact upstream revisions of that image, remote CI run and x86-64 behavior were not independently reproduced. Image and archive provenance are separate from workspace source identity.
- Safe bounded process control, explicit failure status and a reliable noninteractive panic path are missing. They block an unattended compatibility suite, including reliable crash versus timeout classification.

**Assumptions to validate**

- The first supported profile is the project's ARMv5TE iPAQ with Windows Mobile 6 Classic, with the documented Professional ROM as a separate emulator profile. No blanket Windows CE compatibility is assumed.
- The compatibility goal is a useful stable subset of Rust 1.100.1 plus explicit CE extensions. Core and alloc stay available directly. Divergences should carry a rationale and tests.
- A future runner can obtain a writable private volume and launch a second instance. Confirm both before implementing around that model.

**Open decisions**

1. Which ARM CPU, scheduler, cache and OS combinations can satisfy the atomic contract, and what evidence establishes ordering on the mismatch path?
2. Which vendor SDK, packing rules, stack guarantees, entry convention and ROM exports define the minimum supported ABI?
3. What raw exit values, command-line limits, quoting rules, termination behavior and fault dialogs occur on each target?
4. Which volumes support reliable sync, sharing, large offsets, root enumeration, replacement and file times? Which differences should be explicit SDK errors?
5. What handle, thread, stack and heap budgets and timeout margins are sustainable? What should happen when QPC or event creation fails?
6. Which optional network, timer and UI facilities can be linked without raising the minimum supported ROM? Which must stay separately packaged or capability-gated?
