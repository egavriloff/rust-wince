# Native TLS for Windows Mobile 6

`wince-tls.dll` is an ARMv5TE CE DLL with a C ABI and a single-threaded
`no_std` Rust client crate. The backend is Mbed TLS 3.6.8, statically linked
from its official source archive. `wince-tls-test.exe` resolves the DLL
through the CE loader and records the results beside the executable.
The reference device is HP iPAQ 214, PXA310, Windows Mobile 6 Classic
(CE 5.2). The distinct CERF profile is PXA270, Windows Mobile 6 Professional.

## Backend selection

The experiments used Clang 16.0.6, Rust/Cargo 1.100.1, the SDK ARMv5TE sysroot,
the SDK's CE header set, and its ARM COFF binutils. Candidate Rust dependencies
were vendored outside the workspace for the experiment.

| Backend | Protocol / role | Build result and remaining port work |
| --- | --- | --- |
| Mbed TLS 3.6.8 | TLS 1.2/1.3, client and server | The portable C configuration compiled for ARMv5TE, assembled to CE COFF, and linked as a CE DLL. The first builds exposed the desktop `SecureZeroMemory` and `GetSystemTimeAsFileTime` assumptions. CE zeroization and UTC adapters resolved them. COREDLL supplies a small string/memory subset and `_vsnprintf`. The prototype uses the Apache-2.0 option of the upstream dual license. |
| BearSSL 0.6 | TLS up to 1.2, client and server | All 277 library translation units compiled for ARMv5TE under the CE headers. An intermediate relocatable ELF had 233,542 bytes of text and 2,148 bytes of data. Symbols included `open`, `read`, `close`, `_errno` and `time`; CE integration would provide time and randomness explicitly and omit the Unix seeder. BearSSL uses caller-owned buffers and MIT licensing. |
| wolfSSL 5.9.1-stable | TLS 1.2/1.3, client and server | The upstream bare-metal profile exposes single-threaded operation, callback I/O and a custom RNG. Trials with CE headers exposed missing desktop `vsnprintf`, CE `ctype.h`'s undeclared `_pctype` inlines, and missing time declarations when enabling certificate dates. With the proper headers, `NOMINMAX`, certificate dates and both protocols enabled, `ssl.c`, `tls.c`, `tls13.c` and five other probe units emitted ARMv5TE objects. The ECC unit still failed on conflicting CE typedefs in `sp.h`, and the compiled units retained `CryptGenRandom`, `windows_time` and `gmtime_r` dependencies. No CE PE was linked. GPLv3 or commercial terms apply to this integration. |
| rustls 0.23.49, default | TLS 1.2/1.3, client and server | Ordinary defaults enable `std` and AWS-LC. The pinned CE sysroot build stopped on missing `std` in a dependency. Turning off defaults and compiling the provider-independent `no_std` TLS core with `alloc` passed. The target advertises pointer-width atomics, which the SDK must lower to the CE primitives. Rustls is available under Apache-2.0, ISC or MIT terms. |
| rustls 0.23.49 + ring 0.17.14 | TLS 1.2/1.3, client and server | `default-features = false` plus `ring,tls12` compiled to ARM rlibs. This was an intermediate Linux-target compilation. ring selects ARM assembly including ARMv7 accelerated paths, and its configured randomness path compiles `getrandom` for Linux. CE requires auditing/gating the assembly and replacing the OS-specific entropy and CPU feature discovery before linkage. |
| rustls + RustCrypto 0.0.2-alpha | TLS 1.2/1.3, client and server API | The ARM rlib build passed with default features disabled and `alloc,tls12` enabled. The provider selects `OsRng` internally for ephemeral keys and signing, so replacing only rustls's top-level `SecureRandom` leaves OS-specific calls. The prototype uses no RustCrypto dependencies. |

The Rustls core and ring-enabled crate archives were 6,401,372 and 6,788,220 bytes respectively. The RustCrypto provider archive was 1,569,826 bytes, before its dependencies and final linkage. The ARM sizes are for different build stages and configurations. They are
unsuitable as a like-for-like deployment size comparison. For Mbed TLS the
normal record limit is 16 KiB per direction, plus framing, handshake
structures, parsed credentials and temporary crypto allocations. The
diagnostic records live/peak backend heap payload bytes, which exclude allocator
overhead, stack, socket buffers and caller buffers. It also samples CE
available physical and process virtual memory. CERF and iPAQ timings and
memory readings belong to their individual reports.

See [Mbed TLS 3.6.8](https://github.com/Mbed-TLS/mbedtls/releases/tag/mbedtls-3.6.8),
[BearSSL](https://bearssl.org/), [wolfSSL documentation](https://www.wolfssl.com/documentation/manuals/wolfssl/wolfSSL-Manual.pdf),
[wolfSSL licensing](https://www.wolfssl.com/documentation/manuals/wolfssl/chapter14.html),
[rustls CryptoProvider](https://docs.rs/rustls/0.23.49/rustls/crypto/struct.CryptoProvider.html),
[RustCrypto provider](https://github.com/RustCrypto/rustls-rustcrypto).

Mbed TLS 3.6 is a prototype baseline with an upstream support window through
March 2027. Review TLS and X.509 maintenance and upstream fixes before rolling
out to production. [Upstream release notice](https://github.com/Mbed-TLS/mbedtls/releases/tag/mbedtls-3.6.8)

## Platform contract and entropy

The DLL resolves `CryptAcquireContextW`, `CryptGenRandom`, and
`CryptReleaseContext` from COREDLL. It explicitly acquires the Microsoft
Enhanced Cryptographic Provider with `PROV_RSA_FULL` and
`CRYPT_VERIFYCONTEXT`. This opens an ephemeral provider context without
creating a key container. Nonzero CryptoAPI results follow the CE SDK
contract. Both the TLS 1.2 RNG callback and PSA's external RNG for TLS 1.3 use
this provider. Provider acquisition or generation failure returns the
immediate OS error, and a failed generation disables further TLS handshakes
for that runtime. Shutdown releases the provider. The offline RNG check
requests and wipes a sample and reports status without retaining bytes.

CE 5.0 documents `CeGenRandom` as an alternative on ROMs lacking the
Cryptography Services component. Microsoft’s Windows CE/Windows Mobile
cryptographic module policy describes dependencies on OS and OEM seed inputs,
including platform hardware seed hooks. This prototype accepts only the named
CryptoAPI provider. A callable export and a passing byte request establish
availability, while OEM entropy inputs on the specific iPAQ ROM still
require evidence. Desktop Windows RNG implementation claims do not apply to
this ROM. The TLS engine never sources randomness from the wall clock,
uptime, or network addresses. [Microsoft CE CryptGenRandom](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms938069%28v%3Dmsdn.10%29),
[Microsoft CE CryptAcquireContext](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms884430%28v%3Dmsdn.10%29),
[CE/Windows Mobile provider policy](https://csrc.nist.gov/CSRC/media/projects/cryptographic-module-validation-program/documents/security-policies/140sp560.pdf)

Certificate validity uses CE UTC through `GetSystemTime` and verified
`SYSTEMTIME`/`FILETIME` conversions. An invalid UTC conversion causes
verification to fail. Certificate validation depends on a correctly set device clock. The app uses the SDK's IPv4 Winsock DNS and TCP, including
nonblocking connect and `select`-based I/O timeouts. Its TCP budget is 15 s
across resolved addresses. Its per-phase TLS transport budget is 30 s
for handshake, GET, response, and close. CE DNS resolution is synchronous
and subject to the ROM resolver's own timeout. A transport deadline bounds
socket waits and is sampled at callback boundaries. Pure crypto work runs
synchronously.

## ABI and profile limits

[The public C header](../native/wince-tls/wince_tls.h) describes the
two ABI 1 discovery exports and function table. Load an absolute companion path
with `LoadLibraryW`, resolve UTF-16 names with `GetProcAddressW`, call
`WinceTlsVersion()`, then request table version 1 and check its byte size.
ABI v1 uses ARM base PCS with eight-byte stack alignment at every DLL call
and transport callback, fixed-width scalars and caller-owned buffers.
The Rust bindings are in [wince-tls-client](../crates/wince-tls-client/src/lib.rs).
Source consumers can add it as a local path dependency. Its `Module` owns the
loader reference and supports the [installed system path or an explicit portable path](runtime.md). The runtime and contexts
use borrowed lifetimes to order cleanup. The single runtime in a loaded
module owns the process-wide PSA state for that module. A runtime may
own several contexts driven sequentially by its owning thread.

A C or Rust caller uses the following sequence.

1. Initialize the table and create a client or server context.
2. On the client, load an explicit CA bundle and set a DNS hostname. On the
   server, load a certificate chain and matching unencrypted private key.
3. Attach blocking or deadline-bounded byte callbacks. Callback storage stays
   alive until the context is destroyed. Send/receive can transfer partial
   buffers. A transport may use a TCP stream, a serial bridge or another
   ordered reliable stream.
4. Handshake, query `info`, transfer plaintext and exchange `close_notify`.
   A raw transport EOF before the peer TLS close alert is an error. Read
   after sending the local alert to observe the peer alert when appropriate.
5. Destroy all contexts, shut down, and release the DLL. Details include
   the backend error, CE/Winsock error where meaningful, verification flags,
   and a diagnostic string. A failed handshake or TLS I/O requires a fresh
   context for retry.

The client requires X.509 chain and DNS SAN verification and sends SNI.
The server serves one RSA or ECDSA identity and supports an optional SNI name
restriction for clients sending SNI. DNS hostnames use ASCII A-labels. The
profile uses ephemeral key exchange, AES-GCM/ChaCha20-Poly1305, standard
certificate authentication and explicit CA inputs. It has no client
certificate authentication, ALPN, resumption, 0-RTT, revocation checking,
system root-store import, IP-address identity verification, or DTLS.
TLS PEM bundles must start at the first PEM block. A DER input contains one
exact object. The prototype limits each credential buffer to 1 MiB.
Authenticode signing identities are independent of these TLS credentials.

## Reproduce the build and signed package

Run these commands from the checkout root with the pinned SDK image installed.

```sh
bash tools/fetch-tls-source.sh
bash tests/tls/host.sh
bash tools/build-tls.sh target/wince-tls-unsigned
```

The fetch script verifies the official archive against the pinned SHA-256.
The build script opens a disposable SDK container with networking disabled.
Clang emits ARM state with soft-float ABI, strict alignment and reserved
`r9`. `cargo wince convert-asm` translates the assembly to the CE dialect,
and the ARMv5TE assembler produces COFF. `cargo wince build --dll
--native-archive` links the DLL against the same adapted compiler builtins and
COREDLL. The test EXE is an ordinary Rust CE application linked to WS2.
The build records PE headers, imports, exports, linked disassembly, the
compiler and image identities, source fingerprint and SHA-256 digests.
It leaves unsigned PEs as signing inputs.

With the existing signing identity configured as in [signing](signing.md)
and a readable `WINCE_SIGN_PASSWORD_FILE` in the process environment, run the packaging script.

```sh
bash tools/package-tls.sh target/wince-tls-unsigned target/WinCETls
```

The script verifies the input digests, signs both PEs with
`wince-development` and `legacy-ce-sha1`, runs `cargo wince verify` for
each, and then publishes the deployment directory. The directory includes
the build manifest, signed digests, third-party license, C header and [device
procedure](../examples/wince-tls-test/DEVICE-TEST.txt). Use a new directory
for each build and deployment. The existing [smoke pair](dll-smoke.md)
remains a standalone loader diagnostic.

## Running on CERF and iPAQ

Start with `--offline all` (the default). It exercises a positive
certificate case and untrusted CA, wrong hostname and expired cases using
embedded public fixtures. The fixture validity periods are fixed. These
tests exercise the certificate engine without connecting to a server. The
host tests also verify the failures during live TLS 1.2 and 1.3 handshakes
with OpenSSL. Run `--offline load|exports|abi|init|entropy|kat|certificates`
with one stage name to stop after that stage and its prerequisites. Each run
overwrites `wince-tls-report.txt`.

For a controlled HTTPS endpoint, generate disposable credentials on the host.

```sh
bash tests/tls/make-fixtures.sh target/tls-lan
openssl s_server -accept 4433 -cert target/tls-lan/server.pem \
    -key target/tls-lan/server.key -www -tls1_2
```

Copy only `target/tls-lan/ca.pem` into the app directory. Run the following
argument vector through the CE launcher or a local shortcut. Substitute the
host's reachable LAN address.

```text
--network tls.example.test 4433 / ca.pem 12 192.0.2.10
```

Repeat with `-tls1_3` on OpenSSL and `13` on CE. With a matching DNS entry,
omit the address override and check the DNS stage. The probe requests HTTP/1.0,
caps the response at 1 MiB, checks status line, header completeness and
Content-Length when supplied, and requires a peer TLS close alert. It records
status and byte count. Any final HTTP status can demonstrate transport.
Keep each report with the ROM identity and the deployed binary digests.

## Verification record

| Level | Evidence |
| --- | --- |
| Implemented | The DLL, Rust wrapper and diagnostics use the reviewed v1 ABI. The C engine owns parsed credentials and transfers bytes through callbacks. The CE app owns the loader reference, Winsock resources and incremental report. |
| Host-tested | 12 Mbed TLS/OpenSSL test groups passed, including both protocol versions in both roles, eight real negative handshake scenarios, shutdown, truncation, entropy/clock failures, and memory cleanup. `make test-host` passed 112 Rust and 16 Python cases. |
| Cross-compiled and linked | Fresh ARMv5TE CE PE32 DLL (282,112 bytes) and EXE (101,376 bytes). Checked ARM entries, subsystem 9, DLL relocations and exports, COREDLL/WS2 imports, no PE thread-local storage, and C/Rust indirect calls. The isolated all-example SDK build passed, including the reserve smoke pair. |
| Emulator-tested | CERF 10.4.0, Device Emulator 2008 VGA, PXA270, Windows Mobile 6 Professional, CE 5.2 build 1235. Offline passed both KATs, all four X.509 cases and loading/unloading. Both loopback HTTPS runs returned HTTP 200 and exchanged close alerts. Numeric routing through the SLIRP IPv4 gateway exercised TCP while leaving the ROM DNS resolver untested by these runs. |
| Physical-device-tested | Pending iPAQ 214 access and a signed pair. The named CSP's exact ROM behavior and OEM seed quality remain unverified there. |
| Signed and verified | Pending a readable `WINCE_SIGN_PASSWORD_FILE`. The packaging gate returned before creating the deployment directory. |

CERF ran the unsigned build inputs locally on a disposable copy of the
documented profile with its existing security policy. The peer was OpenSSL
4.1.1. Both network runs reported verification flags zero and returned the
backend heap to zero after destroying the context.

| Protocol | Suite | Handshake | Backend heap after handshake | Peak |
| --- | --- | ---: | ---: | ---: |
| TLS 1.2 | ECDHE-ECDSA-AES256-GCM-SHA384 (`0xc02c`) | 1066 ms | 37,780 B | 41,184 B |
| TLS 1.3 | AES256-GCM-SHA384 (`0x1302`) | 979 ms | 41,156 B | 54,333 B |

| Evidence identity | Value |
| --- | --- |
| Source revision | `dbc424ead4d9b7922e3872bb180310f894f9e130225ef7c5dc1d65b073d5ffe1-dirty` |
| Build input tree SHA-256 | `ed02fcf170116e5e5bddf080974352ff08c1964668af3d87e80b23d2a2218d47` |
| SDK image SHA-256 | `8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9` |
| Compiler | Rust 1.100.1 (`20ddd0171`), Clang 16.0.6 |
| CERF ROM SHA-256 | `a63fc18bc78ad2dcef33252eaf501e681214139b40cda5876dc77a7e754851f6` |
| DLL SHA-256 | `7e12f1c7d6563a43a97abac079425d83ccd8e60b3a71f6220bb1cc9fbfb41d00` |
| EXE SHA-256 | `868f7e2235b09c350156322eeca9bf0785570539025e4485675f9b9928dcc48d` |

The local evidence directory is `target/wince-tls-evidence/`. The tested PE
pair and original inspection manifest are in `target/wince-tls-unsigned-final/`.
