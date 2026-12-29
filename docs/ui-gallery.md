# Stage 4.2 · Native widget gallery

The [gallery](../examples/ui-gallery/src/main.rs) is a small standalone
Windows CE application using [wince-ui](../crates/wince-ui/src/lib.rs).
It exercises the first screen in the [design](ui-design.md).
The user confirmed that the initial gallery launched and its controls
worked in CERF. The VGA refinement is ready for visual testing. Physical
iPAQ verification remains pending.

## Build and launch

Follow the [SDK setup](../README.md#build-an-application) including the
clang-16 host linker. In the SDK workspace run

```sh
cargo build --offline --locked --release -p cargo-wince
target/release/cargo-wince build -p ui-gallery-wince --release --hi-res
```

Copy only `target/wince/bin/ui-gallery-wince.exe` to the storage card.
Launch it in File Explorer. Close leaves the application. A reported
startup or pump error produces a diagnostic dialog and exit code 1.

## Writing a view

Keep a CE application as a staticlib with the existing `#[wince::main]`
entry. Add local paths for `wince` and `wince-ui` as in the
[manifest](../examples/ui-gallery/Cargo.toml). The UI thread owns the
model. A view returns owned descriptions. A reducer updates the model
and can return `Action::None`, `Action::Focus("key")` or `Action::Close`.
The gallery adds a checkbox, edit and Reset to this minimal pattern.

```rust
use alloc::format;
use wince_ui::{Action, Element, Length, Settings, button, label, row};

fn view(count: &i32) -> Element<i32> {
    row([
        button("-", -1),
        label(format!("{count}")).centered().width(Length::Fill),
        button("+", 1),
    ])
}

fn update(count: &mut i32, delta: i32) -> Action {
    *count = count.saturating_add(delta);
    Action::None
}

fn start() -> Result<(), wince_ui::UiError> {
    wince_ui::run(Settings::new("Counter"), 0, update, view)
}
```

- Compose `row`, `column` and single-child `container`. Groups fill
  horizontal space by default. Rows center children vertically. Columns
  align left. Width uses `Length::Shrink`, `Px(u16)` or `Fill`. Spare
  pixels go to earlier fills. Heights follow content and the theme.
  Use `.spacing(px)` for gaps and `.padding(px)` for inside edges.
- `label` clips literal single-line text. Buttons clone their message on
  activation. `checkbox` takes the current value and a `fn(bool) -> M`
  for the next value. `.enabled(false)` disables a button or checkbox.
  Give interactive leaves unique static keys when their order can change.
  Unkeyed leaves use flat paint order. Group keys have no effect.
- `text_input(value, Msg::Name).key("name")` requires a stable key and
  a `fn(String) -> M`. Mirror the new string in the model. The same
  native child persists while the key matches. Equal text skips native
  writes to preserve selection. Programmatic changes are read back.
  Notifications must match child HWND and control ID. Invalid UTF-16 is
  deferred while typing and rejected on blur. The model must contain
  at most 128 UTF-16 units with no embedded NUL or line breaks.
- Extend the gallery with another function returning `Element<Msg>` and
  add it to the outer column. Add the event to `Msg` and `update`.
  Edit `theme()` to return a different `Theme { ..Theme::default() }`.
  The same function supplies group margins and window settings.

## Rendering and lifetime

The provisional theme uses opaque light gray, a blue accent, 6 px gaps
and padding, and a 10 px outer margin. At VGA it targets a 56 px button,
a 52 px editor, a 44 px checkbox row with a 28 px mark, and a 2 px focus
outline. Measured content can increase a control's intrinsic height.
Choose a `Font::Face` and cell height or use `Font::DefaultGui` or
`Font::System`. The default requests Tahoma at a 24 px cell height with
stock-font fallback on creation failure. The editor uses the same
font and keeps its native border, colors and selection.

### Scaling and shell bounds

The initial EXE declared WinCE subsystem 3.0 and omitted a high-resolution
resource. Windows Mobile has a compatibility mode that can expose QVGA
coordinates and double pixels on VGA screens. The old PE makes this a
plausible explanation for the reported visual size. The earlier CERF run
did not record client or display dimensions. The new `--hi-res` option
sets subsystem 5.2 and embeds the named `CEUX/HI_RES_AWARE` resource.
See [VGA behavior and subsystem versions](https://www.hjgode.de/wp/2011/09/05/remote-desktop-mobile-on-vga-devices-qvga-applications-do-not-scale-well/)
and [the CEUX resource format](https://public.kitware.com/Bug/view.php?id=7919).

Layout, GDI text measurement, painting, child-window placement and hit
testing use the same device-pixel space. The font requests a positive
GDI cell height and layout uses the returned text extent directly. There
is no DPI multiplier or conversion from 96 DPI units in the application.
Host tests check the expected geometry and the PE check verifies VGA
opt-in. Capture a 1:1 CERF image to confirm physical dimensions and font
appearance on the updated build.

The viewport starts with `GetClientRect` and intersects it with the
shell work area. When the SIP is visible it also uses the visible desktop
and clips above any overlapping panel. The gallery reserves a 36 px
bottom strip for a shell SIP button overlay. This is a theme option and
intersects the other bounds, so it does not add another gap when the
shell has already reserved at least that much space. Both ends of
screen-space rectangles are converted to client coordinates. Painting,
hit testing and edit placement share the resulting viewport origin.
See [CE SystemParametersInfo](https://learn.microsoft.com/en-us/previous-versions/windows/embedded/ms940383%28v%3Dmsdn.10%29).

Each model change rebuilds a bounded description and measures UTF-16 with
the selected font. The renderer compares old and new geometry, contents,
focus and press state, invalidates the combined damage and paints on
`WM_PAINT`. A changed viewport or scroll offset forces full damage.
The callback borrows an immutable snapshot. The root clips children,
paints opaque fills and restores DC state. Seven brushes live for the
run. A created font stays alive through child destruction. Stock fonts
and the module are borrowed. Painting uses direct GDI without
an animation loop or full-screen bitmap.

The [U1 boundary](../crates/wince-ui/src/native/mod.rs) is deliberately
limited to **one top-level window**. Start on the entry thread and give
`run` exclusive use of its queue. Never open modal dialogs, block or run
a second pump from view or update. The class is registered exclusively.
An ARM adapter aligns the incoming stack. A thread-local, reference-counted
bridge is attached after hidden creation. Each run gets a new route and
queue. The callback never receives a model pointer. Close and destroy
flags stay independent of the bounded queue. The pump alone reduces
messages and initiates destruction. A detached route cannot schedule
another destroy. The parent owns any remaining edit at teardown. Failed
destruction or unregister leaves referenced storage alive until exit.
Treat `UiError::Cleanup` as fatal. Normal last-window close leaves no
posted quit. An external nonzero quit becomes `UiError::Quit`.

## Limits and remaining acceptance

- One root, one edit, 256 description nodes, depth 32, at most 4096
  UTF-16 units per other leaf and 64 pending callback events. Overflow
  ends the run with an error. Allocation failure can abort. No worker
  delivery, arbitrary scrolling, multiline input or
  general multi-window support. Content can clip on very small clients.
- Focus automatically reveals vertically. A partially visible edit is
  hidden. Optional COREDLL SIP functions request the keyboard on focus
  and hide it only when opened by the gallery. Locked or unavailable
  panels require manual input. An overlapping floating SIP reserves the
  space below its top edge. Floating panels, IME composition
  and shell behavior need device checks.
- No claims about visual quality, power, latency, resource stability,
  interlocked ordering or the vendor r9 convention follow from linking.

Run this checklist independently on [CERF](emulator.md) PXA270, WM6
Professional CE 5.2.1235 and HP iPAQ 214 PXA310, WM6 Classic CE 5.2.1711.
Record actual ROM, EXE digest, display settings, observations and failures.

1. Launch at 1:1 display scale. Measure the button, editor, checkbox and
   focus outline, then verify both bottom actions clear the SIP button
   with the panel closed. Open the SIP and confirm the focused editor
   and the actions can be reached. Cover and reveal. Confirm the idle pump sleeps and wakes for
   input, paint and sent-only messages. Check zero-handle queue wait support.
2. Reset starts disabled. Tap + twice and − once to obtain 1. Check
   Step by 10 and tap + to obtain 11. Press, drag outside and release
   without increment. Check the focus border and checked mark.
3. Enter a Unicode name. Change the count, confirm text and selection
   survive, then Reset. Expect zero, unchecked, empty text and disabled
   Reset. Check panel show/hide, manual toggles, keyboard occlusion,
   long text, orientation, focus loss and resume during capture.
4. Traverse with Tab, Shift+Tab or delivered direction keys. Space and
   Return activate on release. In the edit, arrows and spaces remain
   native and Return advances focus. Record actual hardware key mapping.
5. Close and relaunch repeatedly. Inspect resource counts, flicker,
   input latency and missed activations. Before broadening U1, run the
   separate two-root, recycled-handle, failure injection, nested close
   and quit-code probes in the [design acceptance plan](ui-design.md#native-gates-and-evidence-to-retain).
   These probes remain pending. The gallery is interactive and separate
   from the unattended [compatibility runner](compatibility.md).

## Initial Stage 4.2 build record

- Source `2fc411d11dc03d31d9c5e45dd8d02fa40435351b3dad1326acfc89c3f32c288f-dirty`
  with build ID `bda16f5bb8f17b575a1dd902938769d6e8c36f8d5c4ca5ec5dede30a12327404`.
- SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`,
  Rust/Cargo 1.100.1, rustc `20ddd0171`, LLVM 23.1.5, Linux ARM64,
  clang-16. The existing unstable strict-alignment warning persists.
- Gallery `ui-gallery-wince.exe`, 68,608 bytes, SHA-256
  `20c3a918a81dc53b71f78ff7dd3a40a42723e3ed269d87783e655f5f37267803`.

| Level | Evidence |
| --- | --- |
| Implemented | Single-root run, direct drawing, keyed editor, counter, checkbox, Reset and Close. Multi-root U1 validation remains open. |
| Host-tested | Formatting, workspace and all-target checks passed. 81 Rust tests passed (10 UI, 2 gallery, 67 harness, 2 CLI), seven expected type rejections and eight Python tests. The [C probe](../tests/ui.c) checked layouts, constants and 29 function signatures against the ARM CE 5.2 header view. All 29 symbols were present in libcoredll.a. |
| Cross-compiled and linked | Fresh `wince-test` and `check-ce` builds produced the same runner digest. All 13 examples and the runner passed PE checks. The 12 earlier examples matched the prior manifest. Gallery PE32 ARM WinCE, subsystem 9, entry RVA 0x1000, COREDLL only. Inspected stack arguments for measurement, drawing and waiting, entry alignment and the UI callback at VA 0x11048 saving r4–r11/LR, aligning SP and returning with bx lr. |
| Emulator-tested | Pending manual launch and checklist on CERF. |
| Physical-device-tested | Pending manual launch and checklist on the HP iPAQ. |

The verification run used the Makefile targets with the host output
directory redirected to `target/ui-verified` to preserve the earlier SDK
artifacts. Its `inspection/manifest.txt`, PE listings and `run.log` are
local build outputs. Only the gallery was copied to the regular binary
directory and compared byte-for-byte. The existing native journals
describe earlier SDK runs only.

## VGA refinement build record

The CERF shared folder contains `ui-gallery-vga.exe`, a byte-for-byte
copy of the isolated build's `ui-gallery-wince.exe`. The first gallery
EXE remains available for comparison.

- Source `2fc411d11dc03d31d9c5e45dd8d02fa40435351b3dad1326acfc89c3f32c288f-dirty`
  and build ID `5b85faf15927380a3e7475e44ac09d7643d74e305dbd7d780479945531c3b464`.
- SDK image `sha256:8b803c32952927fedc719acad958bb76bfa4553a21f816f3d24e4fb32c80b1f9`,
  Rust and Cargo 1.100.1, rustc `20ddd0171`, clang-16.
- EXE size 70,144 bytes, SHA-256
  `8c03d06261f01a9761bc7a2df0c9562f19ac3f628556722bc160129ba06aa02b`.

| Level | Evidence |
| --- | --- |
| Implemented | Configurable control and font metrics, device-pixel layout, shell work area and SIP clipping, opt-in VGA linking. |
| Host-tested | Formatting and workspace checks passed. 83 Rust tests passed, including 12 framework and two gallery cases. Eight Python tests and seven expected type rejections passed. CE header layout and signature checks and all 31 COREDLL symbol checks passed. |
| Cross-compiled and linked | All 13 examples and the runner passed PE checks. The 12 previous examples matched their prior hashes. The gallery is ARM WinCE PE32 with entry RVA 0x1000, subsystem 9 version 5.2, COREDLL only, and the named CEUX resource. The ARM adapter check passed. The pinned strict-alignment warning persists. |
| Emulator-tested | User confirmed the initial gallery worked. The new EXE awaits visual comparison at 1:1 scale. |
| Physical-device-tested | Pending on the HP iPAQ 214. |

The full native manifest and verification log are under
`target/ui-density-final`.
