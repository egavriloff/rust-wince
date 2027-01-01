# rust-wince

An experimental Rust SDK and toolchain for developing native Windows CE and Windows Mobile applications using modern Rust and Cargo.

The initial target is the HP iPAQ 214 running Windows Mobile 6 Classic.
Applications use `core`, `alloc`, and a growing set of Rust APIs for Windows CE.

## Goals

- Native ARMv5TE applications.
- Modern Rust and Cargo tooling.
- Cross-compilation from Linux and macOS using Docker.
- Safe and idiomatic Rust abstractions over the Windows CE API.
- Native graphical user interfaces.
- Minimal external dependencies.
- Small native executables.

## Example

```rust
#![no_std]
#![no_main]

#[wince::main]
fn main() {
    wince::message_box("Hello, Windows CE!");
}
```

The stripped [hello example](examples/hello) was 3.5 KiB in the audited SDK image.

## Getting Started

### Requirements

- Docker with Linux containers
- Make
- Network access for the initial SDK build

### Build the SDK

From the repository root, build the image and enter the development container.

```sh
make build
make shell
```

The repository is mounted at `/workspace`. The image includes Rust 1.100.1,
the custom sysroot, the Windows CE tools, and `cargo-wince`.

### Build an application

Inside the container, select the host linker for the procedural macro
and build the example from the workspace root.

```sh
case "$(rustc -vV | sed -n 's/^host: //p')" in
    aarch64-unknown-linux-gnu) export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=clang-16 ;;
    x86_64-unknown-linux-gnu) export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang-16 ;;
esac
cargo wince build -p hello-wince --release
```

The executable is available on the host at `target/wince/bin/hello-wince.exe`.
Transfer it to a compatible device or follow the [emulator instructions](docs/emulator.md).

For a new workspace application, follow [the example manifest](examples/hello/Cargo.toml).
Use a unique package name under `examples/`, disable automatic binaries,
and declare `src/main.rs` as a `staticlib`. The entry macro expects `fn main()`.

### Signing and packaging

The [WinCE Runtime guide](docs/runtime.md) covers the shared TLS DLL and CA
bundle, the paired Runtime and Browser CABs, and device validation.

The [native browser guide](docs/browser.md) covers the WinCE Browser,
its HTTPS runtime, the CERF fixtures and signed packaging.

Use `cargo wince build --signed` on a configured signing host to publish a
verified EXE, or `cargo wince finalize --signed` for an already linked ARM PE
DLL or EXE. Set `WINCE_BUILD_SIGNING=required` for automatic signing in a
project and use `--unsigned` for a diagnostic build. The
[signing guide](docs/signing.md) covers external key storage, CAB signing,
Windows Mobile trust bootstrap and device validation.

The [Rust DLL smoke test](docs/dll-smoke.md) builds a DLL with
`cargo wince build --dll <exports.def>` and packages a signed DLL and
its dynamic-loading EXE for the HP iPAQ 214.

Use `cargo wince shortcut` to generate a Windows CE text shortcut from a
host output path, an absolute device executable path and individual arguments.

```sh
cargo wince shortcut 'Open Notes.lnk' '\Program Files\Notes.exe' '\My Documents\Notes.txt'
```

The command writes or replaces the output `.lnk` with a decimal character count,
`#`, and the quoted command. It accepts ASCII single-line arguments and up to
255 characters in the encoded command. Supply arguments as separate shell
words, including any leading dashes. [CE shortcut format](https://developer.toradex.com/windows-ce/knowledge-base/shortcut/),
[Windows CE target buffer and path quoting](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/aa453680(v=msdn.10)).

### Host checks and editor setup

Open the repository root in Zed or another rust-analyzer editor. Keep Cargo on
the default host target and leave procedural macro expansion and check on save
enabled. Run these commands from the checkout with a local Rust toolchain.

```sh
cargo check --offline --locked --workspace
cargo check --offline --locked --workspace --all-targets
cargo test --offline --locked --workspace
```

The runner and examples share sources across Cargo package roots using
`#[path]`. Set rust-analyzer to index the normal library configuration so
navigation in the runner follows its SDK imports. Add the **absolute** path to
this checkout's `crates/wince/src` as a shared source directory so those
modules resolve. In Zed, merge the following into the checkout's local
`.zed/settings.json` and restart the language server.

```json
{
  "lsp": {
    "rust-analyzer": {
      "initialization_options": {
        "cfg": { "setTest": false },
        "check": { "allTargets": true },
        "vfs": { "extraIncludes": ["/absolute/path/to/rust-wince/crates/wince/src"] }
      }
    }
  }
}
```

Other clients can set the same options under `rust-analyzer` in their workspace
settings. Test-only modules appear inactive in the library view. Cargo
check-on-save still diagnoses them through `--all-targets`.
[rust-analyzer configuration](https://rust-analyzer.github.io/book/configuration.html)

Host checks cover the SDK and the platform-independent Rust in CE packages.
Use the pinned SDK for ARM-only code, including the entry and callback
assembly, stack-alignment probes and 32-bit layout assertions. Inside the
SDK, with the host linker selected as above, this checks the target libraries
without changing the workspace default target.

```sh
RUSTFLAGS="--sysroot ${WINCE_RUST_SYSROOT} -C target-feature=+strict-align" \
    cargo check --offline --locked --workspace --lib --target armv5te-unknown-linux-gnueabi
```

Run `make check-ce` from the host for release code generation, linking and
PE inspection. Run the compatibility executable on CE when runtime evidence is
needed.

### Networking

[Stage 3.4b](docs/compatibility.md#stage-34b-networking) supports IPv4 TCP
and UDP, native hostname lookup, nonblocking I/O, timeouts and shared socket
clones. TCP and UDP read/write timeouts use nonblocking I/O and select on CE. Native socket options can return Unsupported on a particular ROM. IPv6 is available for address manipulation only. For example, inside
a function returning `wince::io::Result<()>` you can exchange a datagram
without an external connection.

```rust
use wince::net::{Ipv4Addr, UdpSocket};

let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
let sender = UdpSocket::bind("127.0.0.1:0")?;
sender.send_to(b"hello", receiver.local_addr()?)?;
let mut buf = [0; 16];
let (n, from) = receiver.recv_from(&mut buf)?;
assert_eq!(&buf[..n], b"hello");
assert_eq!(from, sender.local_addr()?);
```

Apps using sockets require the updated `cargo-wince` linker and the ROM's
`WS2.dll`. The 12 non-networking examples have no WS2 import.
With an older SDK image, build the workspace CLI inside the
SDK with the host linker selected above and run
`target/release/cargo-wince build -p <package> --release`.
The compatibility targets already build this CLI.

### Compatibility testing

From the host checkout with the SDK image and Python 3.9+ available, run

```sh
make test-host
make wince-test
# Or build and inspect the runner and all examples
make check-ce
```

Copy only `target/wince/bin/wince-test.exe` to a writable CE directory.
Launch it in File Explorer and export `wt-<run>\test-results.jsonl`
from beside the EXE. The final dialog gives the full path.
Use `make report REPORT=/path/to/test-results.jsonl` on the host.

See the [runner guide](docs/compatibility.md) for filters, timeouts, recovery,
baseline comparison and device checks, and the [API inventory](tests/inventory.json)
for stable case IDs.

### Development

Run these checks in the same container shell.

```sh
cargo fmt --all -- --check
cargo wince build -p sync-wince --release
cargo wince build -p env-wince --release
cargo wince build -p process-wince --release
```

The process example expects `\Storage Card\env-wince.exe` on the device.
The filesystem and I/O demos require new directories at
`\rust-wince-test` and `\rust-wince-io`. They refuse to reuse existing directories.

`make stop` stops the development container. `make shell` reuses it.
After rebuilding the image, exit the old shell and save any container-only
work before using `make clean` and `make shell` on the host. `make clean`
removes the named container. The mounted repository and its build outputs remain.

Changes to the SDK crates are visible through the mount. The installed
`cargo-wince` and compiler builtins come from the image. Rebuild the image
to pick up toolchain changes or follow the [ARM build workflow](.agents/skills/wince-arm-toolchain/SKILL.md).

## Native widget gallery

The optional [wince-ui](crates/wince-ui) library adds a declarative view,
direct GDI rendering and one native text field. The five SDK crates remain
independent of the UI library. Build the [gallery](examples/ui-gallery)
inside the SDK using the host linker setup above.

```sh
cargo build --offline --locked --release -p cargo-wince
target/release/cargo-wince build -p ui-gallery-wince --release --hi-res
```

See the [gallery guide](docs/ui-gallery.md) for the API, theme, current
limits and manual CERF and HP iPAQ checks. The user confirmed the initial
gallery worked on CERF. Visual testing of the VGA refinement is pending.

## Architecture

| Crate | Description |
| --- | --- |
| [cargo-wince](crates/cargo-wince) | Host Cargo subcommand, assembly conversion, compiler builtins, and linking. |
| [wince-sys](crates/wince-sys) | Low-level Windows CE API bindings and system types. |
| [wince-runtime](crates/wince-runtime) | Process heap allocator, memory support, and panic handler. |
| [wince-macros](crates/wince-macros) | Procedural macro that generates the native entry point. |
| [wince](crates/wince) | High-level Rust APIs and application support. |

The [Docker build](toolchain/Dockerfile) prepares a custom Rust sysroot
with `core`, `alloc`, and `compiler_builtins` for `armv5te-unknown-linux-gnueabi`.
A separate compiler builtins archive adapts ARM atomic helpers to Windows CE.

`cargo wince build` uses release mode and fat LTO to emit ARM assembly.
It converts sections and directives, assembles a Windows CE COFF object,
links against the adapted builtins and COREDLL import library, and strips
the PE executable. Intermediate files are in `target/wince/build/<package>/`.

The Cargo workspace uses local dependencies only. Building the SDK image
also requires external toolchain sources and system packages.

## Development Status

The SDK is in early development. Its APIs follow the Rust standard library
where practical. See the [API inventory](docs/audit.md#api-inventory)
for differences, missing functionality, and verification status.

| Module | Available functionality |
| --- | --- |
| `wince` | `#[wince::main]`, `message_box`, and `text_dialog`. |
| `collections`, `hash` | Alloc collections, `HashMap`, `HashSet`, entry APIs and custom hashers. Default seeds can be predictable on provider failure. |
| `ffi` | Lossless OS strings and NUL-terminated UTF-16 strings. |
| `path` | CE paths, components, ancestors, name and extension editing, and filesystem queries. |
| `fs` | Files, resizing, shared handle ownership, directory traversal, metadata, read-only attributes and timestamps. |
| `io` | Cursors, stream adapters, vectored I/O, formatting, buffering, line writers and copy. |
| `env` | Lossless executable and temporary paths, raw command line, `args` and `args_os`. |
| `process` | OS-string commands and arguments, spawn, cached status, child ID, polling, bounded wait, kill, close and exit. |
| `time` | `Duration`, `Instant`, `SystemTime`, and the Unix epoch. |
| `thread` | Named and scoped threads, stack requests, join and polling, parking, sleep, yield, and TLS via `wince::thread_local!`. |
| `sync` | `Arc`, `Weak`, mutexes, condition variables, reader-writer locks, barriers, `Once`, `OnceLock`, and `LazyLock`. |
| `sync::mpsc` | Unbounded, bounded, and zero-capacity channels. |

### Verification

The [CI workflow](.github/workflows/ci.yml) checks formatting, builds all
examples, checks for nonempty executables, and uploads them for seven days.
The examples are interactive programs. CI does not run them on Windows CE.

At revision `d4e0754`, all 12 examples built and linked in a local ARM64
SDK image. The [audit](docs/audit.md) records host checks, PE inspection,
and the remaining runtime checks. No emulator or device run was performed
as part of that audit.

Before Stage 3.1 the native runner completed the baseline suite on both reference
profiles. Each run recorded 86 SDK passes, 14 matching supervisor self-tests,
and zero unexpected outcomes or SDK skips.

| Profile | Reported OS build | Run |
| --- | --- | --- |
| HP iPAQ 214 (PXA310, Windows Mobile 6 Classic) | CE 5.2.1711 | `0009b005` |
| CERF (PXA270, Windows Mobile 6 Professional) | CE 5.2.1235 | `0350c237` |

The cases exercised atomic publication, synchronization, bounded and
rendezvous channels, filesystem cleanup, and child process supervision.
Formal ARM memory ordering and full ABI validation remain open. See the
[native reports and build identity](docs/compatibility.md#verified-native-runs)
and the [audit follow-up](docs/audit.md#native-verification-follow-up).

The corrected Stage 3.1 runner recorded **102 SDK passes and 14 matching
supervisor self-tests** on both CERF (CE 5.2.1235, run `040606d4`) and the
physical HP iPAQ 214 (CE 5.2.1711, run `000c0096`). Each run had zero unexpected
failures, zero SDK skips and confirmed cleanup for all 116 cases. The runs
exercised the expanded I/O, filesystem, OS string and path APIs, shared
file-handle ownership, and Rust stack alignment after ARM process entry.
See the [Stage 3.1 journals and build identity](docs/compatibility.md#stage-31-verified-native-runs).

The [Stage 3.2 concurrency changes](docs/compatibility.md#stage-32-threads-synchronization-and-tls)
passed all **114 SDK cases and 14 supervisor self-tests** on CERF
(CE 5.2.1235, run `043391e6`) and the physical HP iPAQ 214 (CE 5.2.1711,
run `000e3427`). Both runs confirmed cleanup for all 128 cases, with zero
unexpected failures and zero SDK skips. TLS destructors run on normal SDK
worker return.

Stage 3.3 passed **121 SDK cases and 14 supervisor self-tests** on CERF
(CE 5.2.1235, run `0446a5c5`) and the physical HP iPAQ 214 (CE 5.2.1711,
run `0010c909`). Each run confirmed all 135 cleanups, with zero unexpected
failures, zero SDK skips and no regressions against Stage 3.2. See the
[Stage 3.3 verification record](docs/compatibility.md#stage-33-verified-native-runs).

## Roadmap

### Version 1.0

The first major release will focus on a practical SDK for native Windows CE
applications without requiring the full Rust standard library.

- [x] ARMv5TE cross-compilation and native PE generation
- [x] Initial system, file, I/O, path, time, thread, and synchronization APIs
- [x] Initial environment, child process, and dialog APIs
- [ ] Validate ARM calling conventions, atomic ordering, and synchronization safety
- [x] Exercise panic reporting, process exit, timeouts, and child termination on both reference profiles
- [x] Complete the isolated compatibility suite on CERF and the reference iPAQ
- [ ] Expand I/O, filesystem, environment, process, and timer support
- [ ] Networking and application resources
- [ ] SDK documentation, examples, and reproducible prebuilt images

### Native UI Toolkit

- [ ] Window and resource ownership, callbacks, and message loop
- [ ] Controls, layout, input, and device-specific UI testing

### Future Versions

- [ ] Dedicated Windows CE Rust target
- [ ] Rust standard library (`std`) port
- [ ] Improved compatibility with third-party Rust crates
- [ ] Simplified compilation pipeline
- [ ] Native SDK installation without Docker
- [ ] Expanded device and OS compatibility

## Target Hardware

The initial development target is the HP iPAQ 214 Enterprise Handheld.

| Specification | Details |
| --- | --- |
| Processor | Marvell PXA310 |
| Architecture | ARMv5TE |
| CPU frequency | 624 MHz |
| RAM | 128 MB |
| Display | 480 × 640 VGA |
| Operating system | Windows Mobile 6 Classic |
| Windows CE kernel | 5.2 |

## Emulation

[CERF — CE Runtime Foundation](https://github.com/gweslab/cerf) is used for
development and testing. The [reference configuration](docs/emulator.md)
uses Windows Mobile 6 Professional and an emulated PXA270.

The Makefile targets expect an existing CERF source checkout with
`build.py` at `target/emulator/cerf/build.py`. Follow the upstream build
requirements before running these commands on an Apple Silicon Mac.

```sh
make emulator-build
make emulator-install
make emulator
```

The installation lives under `.local/emulator/`. `make emulator-clean`
deletes the CERF source checkout, vcpkg, and build caches after checking
for the installed app. Keep local changes elsewhere before using it.

CERF and Windows CE system images are distributed separately from the SDK.

## Current Limitations

- Applications use `#![no_std]`, `staticlib` targets, and release builds.
- The intermediate target selects Linux and Unix conditional code. Third-party crate compatibility is limited.
- The ARM code generation flags include unstable options. The formal ABI and memory ordering contracts remain open.
- A panic requests whole-process termination with code 101. No unwinding or recovery. Verify exit behavior on each ROM.
- `DirEntry::file_name` returns `OsString`. Use the lossless path accessors for arbitrary native names. Append uses separate seek and write calls. See the [application contract](docs/compatibility.md#application-contract).
- Process support lacks output capture. Termination and timed waits have been exercised on the two reference ROM builds.
- Stage 3.4 passed on CERF and the HP iPAQ 214 with 137 SDK passes and 14 matching supervisor self-tests each. Both ROMs reject UDP IP_TTL get and set with WSAENOPROTOOPT. IPv6 support covers address representation. External DNS and LAN connectivity remain unverified. [Native verification](docs/compatibility.md#stage-34-final-native-verification)
- The initial UI library supports a single root and one single-line edit. Multi-window support and resource packaging are pending.
- Compatibility with other devices and Windows CE versions remains unverified.

## Acknowledgements

Special thanks to the developers keeping the Windows CE ecosystem alive:

- [CERF](https://github.com/gweslab/cerf) — Windows CE emulation and testing on modern systems.
- [Max Kellermann](https://github.com/MaxKellermann) — Windows CE toolchain and runtime ports.
- [ce-toolchain](https://github.com/Hedy88/ce-toolchain) — a valuable reference for building the Windows CE cross-compilation environment.

## SDK readiness

Stage 3.5 is ready for wince-ui development on CERF and the HP iPAQ 214.
Both profiles passed 144 SDK cases and matched all 14 supervisor self-tests.
The callback adapters, atomic publication regressions, UTF-16 concatenation
and socket policy synchronization passed on both ROMs. General ABI and
interlocked memory-ordering guarantees remain open.

U1 is mandatory framework design work. Define window ownership, callback
reentrancy, destruction and message-loop behavior before exposing safe
controls. Markdown storage recovery is deferred to application development.
See the [Stage 3.5 audit](docs/audit.md#stage-35-implementation-follow-up)
and [native verification record](docs/compatibility.md#stage-35-verified-native-runs).

## Documentation

- [Technical audit, API inventory, and development sequence](docs/audit.md)
- [Emulator setup](docs/emulator.md)
- [Windows Mobile ROM images](docs/rom-images.md)

## Native TLS

See [the TLS prototype and device workflow](docs/tls.md).
