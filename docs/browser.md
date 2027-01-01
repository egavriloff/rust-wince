# WinCE Browser

`wince-browser.exe` is a native high-resolution Windows Mobile 6 application.
It uses the SDK's TCP and DNS APIs, the existing `wince-tls.dll` ABI, a static
HTML/CSS engine in Rust, and the VGA toolkit's GDI canvas. All network loads
run on a single application worker. The CE UI thread owns the address editor,
SIP, navigation and GDI resources.

## Build and package

Install [WinCE Runtime](runtime.md) first, then open `WinCEBrowser.cab`.
Launch **WinCE Browser** from **Programs**. The browser checks the
installed DLL and shared CA bundle on startup. HTTPS uses the Runtime
from the system directory. The browser reports how to install the
Runtime if it is missing, or how to correct an incompatible or damaged
installation.

The [Runtime build guide](runtime.md#build-and-sign) builds both CABs.
For a portable development deployment, use the same staged input bundle
with `bash tools/package-browser.sh "$inputs" target/WinCEBrowserPortable`.
Launch the portable EXE with `--portable` from a CE shortcut. This mode
expects the DLL and CA bundle beside the EXE. Close applications using the
installed DLL before testing a portable DLL of the same name on CE 5.2.

## Use

Enter an HTTP(S) URL or a full CE path such as `\Storage Card\page.html`.
An address without a scheme uses HTTPS. Tap **Go** to load. **Back**, **Next**,
**Home**, **Reload** and **Stop** operate on one navigation stack. Drag
the page with the stylus or use the directional buttons after focusing the
page. **History** lists recently visited locations. **Mark** toggles the
current page in the saved list and **Marks** shows that list. Bookmarks persist
beside the executable when the directory is writable. Use **Source** to
inspect the first 64 KiB of the loaded text and **Info** for connection and
rendering diagnostics. To edit a form field, tap it and use the native editor
and **Set**. Tapping a select cycles through its options.

`browser-report.txt` records the last load. It includes DLL load and ABI
stages for HTTPS, DNS and TCP, the negotiated version and cipher, certificate
verification flags or the failure detail, status and response-body bytes,
parse/layout/paint times, physical and process virtual memory samples, and
total load time. **Info** displays the same report. The installation
directory must be writable. See [the device checklist](../examples/wince-browser/DEVICE-TEST.txt)
for the reference iPAQ 214.

## Implementation and limits

- [wince-http](../crates/wince-http/src/lib.rs) supplies synchronous CE
  GET, HEAD and form POST, redirect and cookie handling, TLS, and
  an incremental response sink. Run it in a worker for user-facing
  callers. See the [TLS backend contract](tls.md) for available protocols
  and verification behavior. DNS uses the ROM resolver and IPv4. A connect attempt can take
  up to five seconds to observe cancellation. An active native DNS
  call must return before cancellation is observed. Socket reads and
  writes sample cancellation between short waits. Cookies are session-only
  with scope restricted to the exact host and matching path, and respect
  Secure. The browser withholds cookies from cross-origin resources.
- [wince-web](../crates/wince-web/src/lib.rs) contains URLs, incremental
  HTTP/1.1 framing, content decoding, an arena DOM, CSS cascade, layout,
  rasters, forms and history. The loader bounds HTTP headers at 32 KiB,
  the main HTML response at 512 KiB, stylesheet data at 96 KiB, individual
  compressed images at 768 KiB, decoded images at 512 Ki pixels, and
  referenced resources at 24 requests per page. A 4 MiB per-page image
  cache shares decoded duplicates and is dropped with the document.
  HTML depth and node count, display-list size, redirect count and
  inflation output have separate bounds.
- Static documents support a subset of HTML recovery, UTF-8, BOM-marked
  UTF-16, Windows-1252/Latin-1 and Windows-1251, common entities, lists,
  tables, links and URL-encoded forms. The cascade supports simple
  selectors, descendant and child selectors, inline and external CSS,
  common box and text properties, and width-based media queries.
  Tables and basic flex rows use equal-width columns, and block widths
  are fitted to the viewport. Text wrapping uses approximate glyph widths.
  The canvas draws visible commands with system fonts and GDI scaling.
- PNG supports noninterlaced grayscale, indexed, RGB and alpha forms
  through 8 bits per channel. JPEG uses the bounded zune decoder.
  Raster alpha is composited on white. JS, SVG, WebP, animation,
  multipart forms and full HTML5/CSS layout remain outside this version.
  Local documents can be opened explicitly. Web links can only navigate
  to HTTP(S), and HTTPS documents suppress HTTP subresources and their
  downgrade redirects. TLS uses SNI with DNS hostname and certificate
  verification. This TLS ABI supports DNS identities, without HTTPS
  numeric-address identity support.
- Actual ARMv5TE probes with the SDK's CE sysroot found target `std`
  dependencies in the tested `html5ever 0.39.0` and `cssparser 0.37.0`
  configurations. Taffy 0.9.2 compiled as an ARM library with `alloc`,
  block and flex features. The browser's own integrated flow handles
  its inline text, tables and hit targets in one display list.
- Local decoder sources are miniz_oxide 0.8.9 (MIT, Zlib, or Apache-2.0),
  adler2 2.0.1 (0BSD, MIT, or Apache-2.0), and zune-core 0.5.6 and
  zune-jpeg 0.5.19 (MIT, Apache-2.0, or Zlib). Their manifests select
  portable modes from path dependencies, and the source is formatted
  by the workspace's rustfmt. The existing Mbed TLS 3.6.8 DLL is built
  with its Apache-2.0 option. The package carries the license files.

## Reproducible test pages

```sh
bash tests/tls/make-fixtures.sh target/browser-fixture-certs
python3 tests/browser/server.py --port 8080
python3 tests/browser/server.py --port 44420 \
    --cert target/browser-fixture-certs/server.pem \
    --key target/browser-fixture-certs/server.key
```

Start the two server commands in separate terminals. The fixture binds
loopback by default. For physical LAN testing bind to the test interface
with `--bind`. The certificates are for a disposable private fixture.
Use a separate portable test installation with the fixture CA as its
`ca-bundle.pem`. Start the browser with
`--portable --fixture-ip 10.0.2.2 https://tls.example.test:44420/` in CERF after
inserting a virtual NE2000 adapter. Copy the application to guest RAM
before removing a transfer CF card on the single-slot reference profile.
The route override only alters the IP for `tls.example.test`. The URL,
SNI, and certificate checks use the fixture's DNS name.

The test server has redirect, gzip, deflate, chunked, CSS, PNG, JPEG, POST,
cookie, slow, oversized and excessive-inflation routes. For a negative TLS
case, open `https://10.0.2.2:44420/`. The fixture certificate only covers
`tls.example.test`.

## Portable-browser verification

See [WinCE Runtime verification](runtime.md#verification) for the two CABs.

| Level | Evidence |
| --- | --- |
| Implemented | Browser, portable engine, CE transport, VGA widgets, diagnostic output and staged signing workflow. |
| Host-tested | `make test-host` passed 126 Rust and 16 Python tests. The browser engine contributed 13 tests, including malformed framing, decompression bounds and both raster formats. The CA preparation tool accepted 110 of 113 roots from the December 3, 2026 Mozilla extraction and validated the complete result through the production loader. Three roots used unsupported signature OIDs. |
| Cross-compiled and linked | Fresh `make check-ce` passed for the browser and the SDK examples. The browser is an ARM CE 5.2 PE32 with entry RVA `0x1028`, subsystem 9, `HI_RES_AWARE`, COREDLL and WS2 imports, no PE thread-local storage, and the SDK callback alignment assertions. The browser is 600,064 bytes and the TLS DLL is 282,112 bytes. |
| Emulator-tested | CERF 10.4.0, Device Emulator 2008 VGA, PXA270, Windows Mobile 6 Professional, CE 5.2 build 1235. Rendered the HTTPS fixture at 480 × 640 with its external stylesheet, PNG, JPEG, list and table. Verified TLS 1.3, the redirect, session cookie, link, Back, Next, fragment scrolling and POST form response. Loaded and painted `https://example.org/` and `https://info.cern.ch/` with public DNS, HTTP 200 and verified TLS 1.3. Loaded and painted `http://neverssl.com/` with HTTP 200. Verified chunked framing, gzip and deflate rendering, rejection of an oversized response, Stop and recovery during a delayed response, and rejection during the TLS handshake for an expired fixture certificate (`verify=0x00000001`). See `target/browser-evidence/` for screenshots and build records. |
| Physical-device-tested | On the HP iPAQ 214, the project owner reports TLS ABI 1, verified TLS 1.3 to Google and ChaCha20-Poly1305-SHA256. See the Runtime guide for the separate CAB checks. |
| Signed and verified | Pending a readable `WINCE_SIGN_PASSWORD_FILE`. The packaging gate stopped before creating the signed deployment directory. |

| Evidence identity | Value |
| --- | --- |
| Source revision | `dbc424ead4d9b7922e3872bb180310f894f9e130225ef7c5dc1d65b073d5ffe1-dirty` |
| Build input tree SHA-256 | `c073842e1ee17b67e8173cc24b591e32906327653da22f2946246aaa859244e0` |
| SDK image SHA-256 | `8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9` |
| Compiler | Rust and Cargo 1.100.1, Rust commit `20ddd0171` |
| CERF ROM SHA-256 | `a63fc18bc78ad2dcef33252eaf501e681214139b40cda5876dc77a7e754851f6` |
| EXE SHA-256 | `6256ce4e1d9f2f6253af836732298a904e066170e3aff4756ff70ddf317e31d3` |
| DLL SHA-256 | `7e12f1c7d6563a43a97abac079425d83ccd8e60b3a71f6220bb1cc9fbfb41d00` |
| Public CA bundle SHA-256 | `fb1fa87b3ead58b3e855ff985f4a7df652f39881a9e7d42c383391de2d8de07a` |

The isolated CERF installation used the public bundle plus the local test CA.
The staged production input uses the public roots only. Repeated navigation
reloaded the document and its images successfully. The diagnostic sampled
available memory during loads, and the host CA-loader check returned its
backend heap to zero. A long-run measurement of whole-process memory
retention is pending.
