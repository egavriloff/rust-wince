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

### Development

Run these checks in the same container shell.

```sh
cargo fmt --all -- --check
cargo wince build -p sync-wince --release
cargo wince build -p env-wince --release
cargo wince build -p process-wince --release
```

The process example expects `\Storage Card\env-wince.exe` on the device.
Use disposable storage for the filesystem and I/O examples. They write
and remove files at fixed paths.

`make stop` stops the development container. `make shell` reuses it.
After rebuilding the image, exit the old shell and save any container-only
work before using `make clean` and `make shell` on the host. `make clean`
removes the named container. The mounted repository and its build outputs remain.

Changes to the SDK crates are visible through the mount. The installed
`cargo-wince` and compiler builtins come from the image. Rebuild the image
to pick up toolchain changes or follow the [ARM build workflow](.agents/skills/wince-arm-toolchain/SKILL.md).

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
| `ffi` | Owned and borrowed NUL-terminated UTF-16 strings. |
| `path` | UTF-8 paths, joining, parent and file names, and metadata queries. |
| `fs` | Files, open options, directory traversal, basic metadata, copy, rename, and removal. |
| `io` | System errors, read, write, seek, buffered streams, lines, and copy. |
| `env` | Executable path, temporary directory, raw command line, and parsed arguments. |
| `process` | Command arguments, spawn, status, child ID, wait, and polling. |
| `time` | `Duration`, `Instant`, `SystemTime`, and the Unix epoch. |
| `thread` | Native threads, join, detach on drop, sleep, and yield. |
| `sync` | `Arc`, `Weak`, mutexes, condition variables, reader-writer locks, `Once`, and `OnceLock`. |
| `sync::mpsc` | Unbounded, bounded, and zero-capacity channels. |

### Verification

The [CI workflow](.github/workflows/ci.yml) checks formatting, builds all
examples, checks for nonempty executables, and uploads them for seven days.
The examples are interactive programs. CI does not run them on Windows CE.

At revision `d4e0754`, all 12 examples built and linked in a local ARM64
SDK image. The [audit](docs/audit.md) records host checks, PE inspection,
and the remaining runtime checks. No emulator or device run was performed
as part of that audit.

Earlier project reports describe successful thread, atomic, synchronization,
and message passing tests on the HP iPAQ 214. They also report emulator
coverage of bounded and rendezvous channels, including timeout races.
Physical validation of these newer channel types remains pending.

## Roadmap

### Version 1.0

The first major release will focus on a practical SDK for native Windows CE
applications without requiring the full Rust standard library.

- [x] ARMv5TE cross-compilation and native PE generation
- [x] Initial system, file, I/O, path, time, thread, and synchronization APIs
- [x] Initial environment, child process, and dialog APIs
- [ ] Validate ARM calling conventions, atomic ordering, and synchronization safety
- [ ] Improve panic reporting, process exit, timeouts, and child termination
- [ ] Automate isolated compatibility tests on CERF and physical hardware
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
- The ARM code generation flags include unstable options. ABI and atomic memory ordering still need device validation.
- A panic puts the calling thread into a sleep loop. There is no stack unwinding or panic recovery.
- Paths require valid UTF-8. File append uses separate seek and write calls.
- Process support lacks a safe kill method, timed wait, and output capture.
- Networking, a general UI toolkit, and resource packaging are pending.
- Compatibility with other devices and Windows CE versions remains unverified.

## Acknowledgements

Special thanks to the developers keeping the Windows CE ecosystem alive:

- [CERF](https://github.com/gweslab/cerf) — Windows CE emulation and testing on modern systems.
- [Max Kellermann](https://github.com/MaxKellermann) — Windows CE toolchain and runtime ports.
- [ce-toolchain](https://github.com/Hedy88/ce-toolchain) — a valuable reference for building the Windows CE cross-compilation environment.

## Documentation

- [Technical audit, API inventory, and development sequence](docs/audit.md)
- [Emulator setup](docs/emulator.md)
- [Windows Mobile ROM images](docs/rom-images.md)
