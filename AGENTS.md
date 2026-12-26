# Rust WinCE SDK

Build a practical SDK for small native ARMv5TE Windows CE and Windows Mobile
applications. Use `core`, `alloc`, and safe Rust abstractions for the CE
features applications need. Favor a reliable subset of Rust's standard API
over exhaustive desktop API coverage.

The physical reference is the HP iPAQ 214 (PXA310, Windows Mobile 6 Classic,
CE 5.2). Routine development uses CERF (PXA270, Windows Mobile 6 Professional).
Treat these as distinct profiles. Broader CPU and ROM support requires its own
evidence. Use [the audit](docs/audit.md) as the primary technical reference and
the [README](README.md) for SDK setup.

## Architecture and dependencies

Preserve the five SDK crates and their boundaries.

| Crate | Responsibility |
| --- | --- |
| `cargo-wince` | Host Cargo subcommand, assembly conversion, adapted builtins, and CE linking. |
| `wince-macros` | Host procedural macro that generates the native entry point. |
| `wince-sys` | Raw Windows CE declarations, constants, and ABI types. |
| `wince-runtime` | Target allocator, memory support, and panic handler. |
| `wince` | Safe application-facing APIs and the entry macro re-export. |

Use local workspace Cargo dependencies only, including for tests and tooling.
Keep target code `no_std`. Examples and native test executables use
`staticlib` packages and the existing entry and build path.

## Build and ARM/CE contract

Keep Rust and Cargo pinned to **1.100.1**. The Docker SDK uses
`armv5te-unknown-linux-gnueabi` as the intermediate Rust target with a custom
`core`/`alloc`/`compiler_builtins` sysroot. Preserve the pinned code generation
and alignment settings. Review Linux/Unix `cfg`s and emitted code for Linux-only
assumptions, including syscalls, TLS, and kernel helpers.

Run `make build` and `make shell` from the host checkout. In `/workspace`,
select the `clang-16` host linker as shown in the [build instructions](README.md#build-an-application).

```sh
cargo fmt --all -- --check
cargo test --offline --locked -p cargo-wince -p wince-macros
cargo wince build -p hello-wince --release
arm-wince-mingw32ce-objdump -p target/wince/bin/hello-wince.exe
```

Substitute the affected packages. Use the [all-example build check](docs/audit.md#repeating-the-build-check)
for shared SDK or toolchain changes. The pipeline emits release ARM assembly
with fat LTO, converts it to CE COFF, and links against the adapted builtins
and COREDLL. Inspect intermediates under `target/wince/build/<package>/`.
Use an isolated build for evidence so stale EXEs cannot mask failures.
`make shell` can reuse an older image or mount. When changing the CLI, use
the workspace-built binary. Rebuild the shared builtins archive only in a
disposable SDK container.

Require ARMv5TE instructions and appropriate alignment in generated code.
Review public-interface stack alignment (8 bytes on the Rust side), saved
registers including platform use of r9, argument and return layouts, and
ARM/Thumb state at entry, imported calls, and callbacks. Assembly conversion
provides no calling-convention adaptation. Check CE headers, import symbols,
layout and calling probes, and reference ROM behavior. For atomics, inspect
success, compare-mismatch, and fence paths and validate the memory ordering
contract on the supported profile. See [A1 and A2](docs/audit.md#arm-and-windows-ce-boundaries).

## Implement and review

- Choose a batch from the [API inventory](docs/audit.md#api-inventory). Use
  the pinned `rust-src` at `$(rustc --print sysroot)/lib/rustlib/src/rust/library`
  in the SDK as the API reference. Read stable `std` exports and their
  `core` and `alloc` implementations where applicable.
- Match stable `std` signatures and behavior where CE supports them. Document
  intentional differences, feature limits, and error behavior alongside the
  public API. Preserve working functionality and implement only behavior
  backed by the platform. Avoid stubs and fabricated results.
- Keep unsafe code at the narrowest boundary and document each safety
  invariant. Check native failure sentinels, capture last error immediately
  when meaningful and before cleanup, and validate output initialization and
  lengths. Review layout, UTF-16 boundaries, pointer and callback lifetimes,
  thread affinity, reentrancy, and any unsafe `Send` or `Sync` claim.
  Distinguish borrowed and owned resources, pair each owned resource with its
  native release operation, and cover partial failure and destruction paths.
- Add regression tests alongside new implementations. Exercise normal
  behavior, edge cases, and relevant failure and cleanup paths. Use host
  fixtures for portable logic and native cases for OS behavior. Keep filesystem
  cases in newly created, owned scratch space and scope cleanup to that space.
- Update API docs and relevant guidance when behavior changes. Preserve audit
  findings and historical evidence. Keep changes focused and use the repository's
  commit style when asked to commit, for example `fix(wince): describe the fix`.
  Commit or push only when requested.

## Verification

Report these independently for each change. Mark any pending check with its
reason and retain failures and skips.

| Level | Evidence |
| --- | --- |
| Implemented | Code and contract reviewed, including unsafe invariants and regression coverage. |
| Host-tested | Applicable cases executed on the host with results and case counts. |
| Cross-compiled and linked | Fresh CE PE with relevant entry, machine, subsystem, imports, and code generation inspected. |
| Emulator-tested | The identified EXE executed on the documented CERF profile with observed results. |
| Physical-device-tested | The identified EXE executed on the reference iPAQ with observed results. |

Record the source revision, compiler and image identity, EXE digest, and
runtime platform and ROM as applicable. Formatting, an empty host test suite,
and successful compilation or linkage supply no runtime evidence. Use
[CERF](docs/emulator.md) for routine runtime checks. Validate major milestones,
toolchain changes, and hardware-sensitive behavior such as ABI, atomics,
timing, suspend, and storage on the iPAQ. Minor changes do not require a
physical run.

## Compatibility testing workflow

Use the [native runner](docs/compatibility.md). Implement a batch of SDK APIs,
add cases and update the [inventory](tests/inventory.json). Run `make test-host`
and `make wince-test`, run the EXE on Windows CE, collect incremental JSONL
results, analyze failures and regressions with `make report`, then fix and repeat.
Initial launch and report transfer may be manual. Emulator automation is
optional and must not gate SDK work.

The supervisor should self-spawn one child per stable case ID, bound
waits and termination/reap, and stop scheduling if cleanup cannot be confirmed.
It should own the report, write and sync start and terminal events
incrementally, and require a matching complete result and exit status to
record a pass. Use a minimal native bootstrap independent of the high-level
APIs under test. Follow the [compatibility testing design](docs/audit.md#compatibility-testing-design)
for prerequisites, outcome classification, and report recovery.

## Development order

Use the [audit findings](docs/audit.md#prioritized-findings) and
[recommended sequence](docs/audit.md#recommended-sequence) to scope work.

1. Establish atomic memory ordering and the ARM/CE ABI (A1, A2), with build and code generation evidence (B1, B2).
2. Make panic, failures, and process exits observable (R1).
3. Establish bounded child supervision and reliable cleanup (PROC1, T1).
4. Build compatibility test infrastructure with durable reporting and isolated scratch space (F1, F2).
5. Stabilize existing SDK behavior (S1, F1–F3, T1).
6. Fill application-facing gaps from the API inventory, guided by CE capabilities.
7. Build the native UI toolkit after defining window, resource, callback, and message-loop ownership (U1).

## Repository skills

- [wince-arm-toolchain](.agents/skills/wince-arm-toolchain/SKILL.md) for
  toolchain changes, build failures, assembly and PE diagnosis, and atomic lowering.
- [wince-ffi](.agents/skills/wince-ffi/SKILL.md) for COREDLL declarations,
  layouts, callbacks, UTF-16, resource ownership, and safe wrapper review.
