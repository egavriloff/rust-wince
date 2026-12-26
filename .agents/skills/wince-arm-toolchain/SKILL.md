---
name: wince-arm-toolchain
description: Trace rust-wince build failures and ARMv5TE code generation through cargo-wince, the custom sysroot, compiler builtins, COFF and the CE PE. Use for toolchain changes or suspected instruction, relocation or atomic lowering regressions.
---

# Trace a Windows CE build

Identify the first stage where a known-good package and the failing package differ. Use the repository README for image setup and host linker selection. Save the image ID, rustc -vV, exact package, command and first diagnostic.

## Select the right compiler inputs

- Check `command -v cargo-wince`. The image installs its own copy. For a CLI-only edit, build `cargo build --locked --release -p cargo-wince` in the container and invoke `target/release/cargo-wince build -p "$pkg" --release` from the workspace root.
- A CLI rebuild leaves the sysroot and builtins unchanged. For edits to atomics, builtins or their assembly conversion, regenerate the archive with the edited CLI in a disposable SDK container. `build-builtins` replaces a shared archive under /opt/wince. Rebuild the image when testing Dockerfile or sysroot changes. A previously created Make shell can still use the old image.
- Use a fresh build directory or isolated source copy for comparisons. An old EXE can survive a failed command. The wrapper writes fixed paths independently of Cargo's target directory.

## Locate the divergence

Run inside the SDK with `pkg` set to the Cargo package name.

```sh
d="target/wince/build/$pkg"
t=arm-wince-mingw32ce
lib=/opt/wince/arm-wince-mingw32ce/lib
diff -u "$d/program.s" "$d/program-wince.s" | head -120
$t-nm -u "$d/program.obj"
$t-objdump -dr "$d/program.obj"
$t-nm "$lib/libcompiler_builtins.a" | grep -E 'Interlocked|__sync_|__aeabi_'
$t-objdump -p "target/wince/bin/$pkg.exe"
```

- Before assembly, check the Rust target cfg, compiler flags across all three producers, section transitions and label references. Compare instruction lines with original assembly. Literal pools can decode as apparent instructions in stripped binaries.
- At link time, distinguish missing helper definitions from missing COREDLL imports. Inspect `$t-objdump -dr "$lib/libcompiler_builtins.a"` for helper bodies and relocations. Check public aliases and mangled labels. Compare archive members before attributing hash differences to generated code.
- At runtime, trace the actual call through entry, callback or helper. Check stack alignment, saved registers and ARM state. For atomics follow both compare outcomes, including loads implemented as compare-exchange with zero. Inspect fences and subword neighbors separately.
- Report the first failing stage, artifacts inspected and remaining device checks. Use [the audit](../../../docs/audit.md) for the original baseline. Keep PE inspection, emulator execution and physical evidence separate.
