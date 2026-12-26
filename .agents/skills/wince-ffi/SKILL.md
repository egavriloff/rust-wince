---
name: wince-ffi
description: Check Windows CE bindings and their safe Rust wrappers in rust-wince. Use when adding or reviewing COREDLL imports, repr(C) layouts, native callbacks, handle ownership or UTF-16 boundaries.
---

# Check a Windows CE boundary

Trace a call from crates/wince or wince-runtime through crates/wince-sys to the import library and the target OS. Record the CE version and the owner of every borrowed buffer, callback and returned handle.

## Establish the declaration

Inside the SDK, search for both the CE declaration and a callable symbol. Substitute the exact API spelling.

```sh
sdk=/opt/wince/arm-wince-mingw32ce
symbol=CreateProcessW
grep -nw "$symbol" "$sdk"/include/*.h
arm-wince-mingw32ce-nm "$sdk/lib/libcoredll.a" | grep -w "$symbol"
```

Follow preprocessor branches and macros. For example, EventModify backs SetEvent, and a header inline such as ExitProcess may have no import. Compare with the matching device SDK or CE documentation when available. Verify the final PE imports and record unresolved ROM availability.

## Check layout and calls

Use parallel C static assertions and Rust const assertions for size, alignment and offsets of every field the OS reads or writes. For the audit's CE 5.2 header approximation, pipe C including windows.h into this command with the sdk variable above.

```sh
clang-16 -target armv5te-unknown-linux-gnueabi -fshort-wchar \
  -D_WIN32_WCE=0x502 -D_WIN32 -D__MINGW32__ -DARM -DUNICODE \
  -isystem "$sdk/include" -fsyntax-only -x c -
```

Compare with Rust compiled for the intermediate ARM target. Repeat with the vendor compiler for ABI-sensitive decisions. Check pointer-sized arguments, signed returns, writable output lengths, callback lifetime and thread affinity. The intermediate target determines the meaning of extern "system". Exercise stack arguments and return values in both directions.

## Review the wrapper

- Identify the exact failure sentinel and when last error is meaningful. Capture errors before cleanup. Check partial initialization on failure and the written extent before assume_init.
- Distinguish invalid file/search handles from null handles. Pair search handles with FindClose and ordinary owned handles with CloseHandle. Separate borrowed GUI resources, window destruction and class lifetime. Check early return, callback reentry and Drop.
- Use the existing wide string types. Check embedded NUL, limits in UTF-16 units, truncation, invalid surrogates, mutability and pointer lifetime through the call.
- Verify every unsafe Send or Sync claim against CE synchronization and destruction rules. Test failure paths and repeated open/close in addition to the happy path. Record which evidence is header-only, linked, emulated or physical.
