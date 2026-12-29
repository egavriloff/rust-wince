# wince-ui design · Stage 4.1

**Proposal.** Build one event-driven Rust view over a native CE window. Keep
the last laid-out view for input and painting. Draw simple controls with
GDI and give text editing to a real Unicode `EDIT` child. Ship a single
counter application first. Make its first visible slice a working +/−
counter that can close cleanly. Exercise two top-level windows in a private
lifetime test before promising safe controls.

Target ARMv5TE, CE 5.2 and Windows Mobile 6. Design for the HP iPAQ 214
(PXA310, 624 MHz, 128 MB, 480 × 640, stylus and buttons). Use
[CERF](emulator.md) for iteration. The display dimensions are a budget.
The client rectangle, system font and input panel determine available space.

## Architecture and scope

| Option | On this device |
| --- | --- |
| Fully retained mutable widget graph | Cheap local changes and stable native handles. Per-widget objects, listeners, parent links and synchronization with application state complicate teardown. One HWND per control also puts layout and styling across many synchronous native calls. |
| Immediate view on every paint or input | Simple description, but exposure would repeat formatting, measurement and hit testing. Capture, caret, scroll and selection still need durable identity. A continuous frame loop wastes idle CPU. |
| **Event-driven hybrid** | Rebuild a small description after model changes. Retain geometry, prepared text, interaction state and the native edit. Expose simply replays the last committed frame. Costs one linear walk per changed view and bounded extra storage during replacement. |

Use Iced's typed messages, SwiftUI's composition and Slint's separation of
appearance from state. Ordinary Rust constructors suffice. No compiler,
reactive dependency graph, async executor, web engine or external crates.

**Future workspace change.** Add `crates/wince-ui` (library, import
`wince_ui`) as a sixth member and `examples/ui-counter` under the existing
glob. The example depends on `wince` and `wince-ui`. The library uses
`core`, `alloc` and local paths to `wince` (strings, TLS, errors),
`wince-sys` (raw CE declarations) and `wince-runtime` (callback adapter).
Keep all five SDK crates usable independently. No reverse dependency,
new entry macro, changes to the dialog API or UI imports in base apps.
Follow the [staticlib setup](../README.md#build-an-application) with
`#![no_std]`, `autobins = false` and the existing release path.

| Private module | Responsibility |
| --- | --- |
| `app`, `view` | Public constructors and run contract, reducer, frame construction, keys and reconciliation |
| `layout`, `input`, `style` | Pure integer geometry, routing, interaction transitions, theme resolution |
| `ce/window`, `ce/pump` | Class, callback, thread registry, event queue, window transactions |
| `ce/gdi`, `ce/edit` | Scoped native resources, measurement, paint, child synchronization and SIP |

Keep the portable modules independent of CE handles. Feed metrics and
events in as data. Use a recording draw sink in tests. One real backend
is enough.

## First application and proposed API

One screen shows a title, count between two buttons, a checkbox that
changes the step, an editable name and Reset. The name survives unrelated
updates. Reset restores zero, step one and empty text in a single update.

```rust
#![no_std]
#![no_main]
extern crate alloc;

use alloc::{format, string::String};
use wince_ui::{button, checkbox, column, container, label, row, text_input,
               Action, Element, Length, Settings};

#[derive(Default)]
struct Model {
    count: i32,
    tens: bool,
    name: String,
}

#[derive(Clone)]
enum Msg {
    Plus,
    Minus,
    Tens(bool),
    Name(String),
    Reset,
}

fn update(m: &mut Model, msg: Msg) -> Action {
    let step = if m.tens { 10 } else { 1 };
    match msg {
        Msg::Plus => m.count = m.count.saturating_add(step),
        Msg::Minus => m.count = m.count.saturating_sub(step),
        Msg::Tens(on) => m.tens = on,
        Msg::Name(s) => m.name = s,
        Msg::Reset => *m = Model::default(),
    }
    Action::None
}

fn view(m: &Model) -> Element<Msg> {
    container(column([
        label("Counter"),
        row([
            button("-", Msg::Minus),
            label(format!("{}", m.count)).width(Length::Fill),
            button("+", Msg::Plus),
        ]).spacing(8),
        checkbox("Step by 10", m.tens, Msg::Tens).key("step"),
        label("Name"),
        text_input(&m.name, Msg::Name).key("name"),
        button("Reset", Msg::Reset),
    ]).spacing(10)).padding(12).width(Length::Fill)
}

#[wince::main]
fn main() {
    if wince_ui::run(Settings::new("Counter"), Model::default(), update, view).is_err() {
        wince::message_box("Counter could not run.");
        wince::process::exit(1);
    }
}
```

All constructors return the same owned `Element<M>`. Rows and columns
accept arrays via `IntoIterator`. Copy borrowed text during construction,
move owned strings and allow static labels to share literals. Store button
messages by value and clone on activation. Checkbox and edit take
`fn(bool) -> M` and `fn(String) -> M`. No callback borrows the model.
`run<S, M: Clone + 'static>` takes the initial state, a reducer
`fn(&mut S, M) -> Action` and a view `fn(&S) -> Element<M>`, returning
`Result<(), UiError>`. `Action` starts with `None`, `Focus(key)` and
`Close`. Every message requests a view refresh. Effects execute after
commit, with close taking precedence. A native quit with nonzero status
is surfaced as `UiError::Quit(code)`. The sample maps all errors to exit 1.

## U1 contract · thread, window and callback

The [audit's U1 requirements](audit.md#p1-decisions-before-gui-work)
apply from the first window. [text_dialog](../crates/wince/src/text_dialog.rs)
demonstrates calls and borrowed resources. Its private nested loop cannot
own this application's lifetime.

1. **Enter once.** Call blocking `run` on the entry thread. It exclusively
   owns the thread queue until return. Reject recursion via a preinitialized
   `wince::thread_local!` slot and concurrent class ownership via exclusive
   registration of a fixed, framework-specific class. Fail on collision,
   including already-exists. Never adopt another registration. Require the
   entry thread by API contract, keep all UI tokens private and
   `!Send + !Sync` via `Rc`, and do not claim a native main-thread ID check.
   No nested pump, modal dialog or blocking work in application hooks.
2. **Register and create hidden.** The run owns the class name as stable
   NUL-terminated UTF-16, borrows the module, uses a null background brush
   and registers once for all roots. Reserve a fresh, nonwrapping window
   generation and storage first. Pass no Rust pointer to `CreateWindowExW`.
   During synchronous creation, unknown HWNDs use `DefWindowProcW`.
   Attach only a successful hidden return, before any more dispatching calls.
   Query actual geometry, create required children, prepare the first frame,
   then show. Recheck liveness after every native step. Test early creation
   messages and destruction during initialization.
3. **Dispatch by lookup.** A thread-local table maps live HWNDs to
   `Rc<Bridge>` containing generation, phase, bounded event storage and an
   immutable paint snapshot. The pump alone owns model, messages and
   reducer. Clone a bridge under a short fallible borrow, then release
   the table. No pointer from window data or message payload is dereferenced.
   Unknown, detached or foreign windows get default processing. Use
   `try_with`, fallible borrows and explicit removal even on errors.
   Main-thread TLS has no normal destructor. Never hold a lock, mutable
   borrow or registry guard across application code, destructors or calls
   that can dispatch. Remove values first and drop outside borrows.
4. **Handle reentry.** The WNDPROC only copies scalar events, marks lifetime
   changes, performs required synchronous painting or delegates to default
   processing. Never run application code there. Each active callback owns
   its bridge reference until return. Record a close request idempotently
   and return zero. Even if `SendMessageW`, focus, moving a child or default
   processing nests close or destruction, the outer operation rechecks
   generation and phase before acting again. Only the outer pump mutates
   application state. Coalesce adjacent moves and resize requests. Reserve
   independent close, destroy and fatal flags so queue exhaustion cancels
   input and reports failure instead of losing an up event silently.
5. **Destroy once.** Follow `Creating → Live → Closing → Detached`.
   Closing rejects new input, cancels capture, stops effects and retires
   child routes. One root owner requests `DestroyWindow` once outside
   callbacks. Parent destruction owns remaining children. On `WM_DESTROY`
   immediately unpublish the matching bridge once, even for unsolicited
   destruction. Do not depend on `WM_NCDESTROY`. A successful native
   destroy also finalizes detachment idempotently. Treat missing or
   inconsistent notifications as diagnostics. Retire queued work by
   generation. Never infer identity from `IsWindow`. Drain stale native
   input before reopening in tests and never post owned pointers.
6. **Finish or roll back.** Reverse successful setup steps on every failure.
   Keep the first meaningful native error before cleanup and include
   secondary failures. Release resources only after callbacks and paints
   finish. Unregister once after the last root is gone, including failed
   startup. If destruction or unregister cannot be confirmed, quarantine
   remaining native-referenced storage and registration until process exit,
   disable further runs and return a fatal error. Never retry against a
   possibly recycled handle. Drop is a fallback, never the only error path.

**ABI.** Use the [runtime adapter](../crates/wince-runtime/src/lib.rs)
in a naked ARM `unsafe extern "system"` WNDPROC with exactly
`(HWND, UINT, WPARAM, LPARAM) -> LRESULT`. Four 32-bit words enter
in r0–r3. Preserve signed LPARAM and result. The adapter saves r4–r11
(including r9) and LR, aligns SP to eight for Rust, restores the incoming
frame, leaves r0 intact and uses `bx lr`. No unwinding, stack arguments
or direct Rust callback entry. Panic terminates the process. Review r9
during imported calls separately. The converter supplies no ABI repair.

### Pump and event order

Use unfiltered `PeekMessageW(PM_REMOVE)` for the whole thread, including
children. Check pending work **after** a peek even when it returns empty,
because sent messages can reenter. Consume `WM_QUIT` once, preserve its
code, close all roots and return without reposting. Normal last-root
closure ends the run locally, without leaving a queued quit. Closing one
of two roots or a child never ends the other. No embedded host loop.

For each ordinary message, first offer navigation keys to the focus
router, then translate and dispatch unconsumed input exactly once. At the
outer boundary handle destruction and faults first, process a bounded FIFO
batch, reduce messages in order, rebuild once, reconcile children and
focus, and invalidate damage. Service native traffic between batches.
Before sleeping recheck all flags and queues. Wait with
`MsgWaitForMultipleObjectsEx(0, NULL, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)`.
On queue wake repeat, on failure capture the error and unwind setup.
Verify zero-handle support, sent-only wake and already-queued input on
both ROMs. If unsupported, test a blocking `GetMessageW` alternative with
a reliable private wake for deferred sent messages, handling −1, zero and
positive results separately. Never silently switch to idle polling.

## Identity, layout and interaction

Flatten descriptions into reusable vectors with parent and child indices.
Keep messages in the pump and publish only drawing data. Use a unique
explicit static key within a root for stateful or reorderable widgets.
Otherwise match by parent identity, child position and kind. A kind change
resets state. Reject duplicate keys before commit. Positional siblings
cannot preserve semantic identity through insertion. Allocate a fresh
generation on replacement. Retain focus, pressed state, scroll offset and
edit association only for matching live identities. Cancel removed captures
and move lost focus to the next enabled target or root. A stale release
cannot activate a replacement. Bound depth (initially 32) and node count
(256) and reject excess before recursive traversal.

- Use signed client pixels and half-open rectangles. Measure bottom up
  under min/max constraints, arrange top down. Use checked widened sums,
  clamp negatives to zero and intersect every child clip with its parent.
  Padding consumes the inside edges. Spacing occurs only between children.
  `Shrink` uses intrinsic size, `Px(n)` requests a constrained size and
  `Fill` takes available space. Root fills the current viewport.
- Row sums widths plus gaps and takes maximum height. Column transposes
  axes. Reserve fixed and intrinsic main sizes first, divide remaining
  pixels evenly among fills, giving remainder pixels in source order.
  Example: width 101, two gaps of 4 and a fixed 32 leave 61 for fills
  of 31 and 30. On overflow fills get zero, clip excess and never wrap
  coordinates. Cross-axis start, center, end or stretch positions children.
  A container insets, aligns one child on both axes and optionally fills
  its background. Labels are single line and clipped initially.
- A vertical scrollable has one bounded-width child with unconstrained
  height. Fill on that axis becomes intrinsic. Clamp offset to
  `0..=max(content - viewport, 0)` after every change. Translate drawing
  and invert that transform for hits. Scroll focused items into view.
  Start with automatic vertical reveal for the demo on small/SIP-reduced
  clients. Add general stylus scrolling later. Avoid overlapping children
  and nested scrollers in the first release.

**Input path.** Decode signed 16-bit client coordinates from
`WM_LBUTTONDOWN`, `WM_MOUSEMOVE` and `WM_LBUTTONUP`. Hit-test visible
enabled nodes in reverse paint order, respecting clips. Offer to the
target then ancestors until consumed. A button or checkbox arms on down,
takes logical focus and requests capture on the root. Verify with
`GetCapture` since `SetCapture` returns the previous owner. Only release
inside the same armed target emits one message. Clear armed state before
releasing owned capture. Cancel on capture change, cancel mode, lost
activation, destruction or failed capture. A vertical drag past a themed
threshold transfers the gesture to the scroll ancestor and cancels click.

Keep one logical focus per root and native focus on root or edit.
Verify transfers with `GetFocus`. Draw a visible focus outline. Tab and
Shift+Tab traverse enabled nodes in declaration order. Map delivered
D-pad directions to previous/next and center/Return or Space to a single
activation on release, suppressing repeated downs. Leave shell-reserved
keys alone. Record actual virtual keys on hardware before mapping extra
buttons. While editing, leave characters, arrows and composition to the
child. Offer Tab for traversal and a tested explicit way back to the
buttons. Never handle translated characters a second time.

## Painting, theme and costs

`Theme` contains opaque RGB roles (surface, foreground, accent, disabled,
focus), stock typography and pixel metrics for padding, gap, focus ring
and minimum targets. Start with system colors using CE's color index
offset and the borrowed default GUI font, falling back to the system
font. Resolve normal, focused, pressed, checked and disabled variants
from a small style enum. Use a mark as well as color for checked state.
Convert RGB to COLORREF at the boundary. Start at 44 px minimum targets
on VGA and enlarge to fit font plus padding. Verify with the stylus.
Refresh metrics, colors and full layout on settings or display changes.

1. Acquire a temporary window DC outside paint. Select the same font for
   measuring and drawing. Prepare UTF-16 once per changed string. Use
   `GetTextExtentExPointW` with explicit code-unit count and the header's
   zero/null optional arguments. Measure a sample line for empty text.
   Draw literal text with `DrawTextW`, `DT_SINGLELINE | DT_NOPREFIX`,
   the same bounds and no mnemonic interpretation. Cache by text, font
   and available width. Invalidate metrics when those inputs change.
2. Keep old and new bounds. Union changed rectangles including removed
   nodes and focus outlines. Full invalidate on resize, theme or scroll
   changes initially. Call `InvalidateRect` without erase, coalescing
   damage. Paint only for `WM_PAINT`, including external exposure. No
   frame timer. Suppress background erase only when the damaged background
   is guaranteed covered.
3. Pair successful `BeginPaint` with `EndPaint` on all paths. Intersect
   `rcPaint`, client and node clips. Fill background first, then visible
   nodes in order. Use `SaveDC` / `IntersectClipRect` / `RestoreDC` and
   skip empty clips. Use `WS_CLIPCHILDREN` on the parent. Paint never
   invokes view, updates state or queries edit text. A nested paint must
   not reuse an active surface. Validate its region and schedule fresh
   damage after the outer paint. Defer replacing in-use resources.
4. Start with direct paint. Add one reusable compatible memory DC and
   bitmap per visible root if flicker warrants it. Create the bitmap from
   the display DC, repaint all layers in the damaged area and copy just
   that rectangle via `BitBlt(SRCCOPY)`. Never copy uninitialized pixels.
   On allocation or blit failure repaint directly, record degradation and
   avoid repeated allocation until resize. Skip zero-sized surfaces.
   On failed paint/clip setup report a fault rather than spin.

| Resource | Release rule |
| --- | --- |
| Window DC / paint DC / memory DC | `ReleaseDC(hwnd, dc)` / `EndPaint` / `DeleteDC` respectively |
| Created brush or compatible bitmap | Restore previous selection first, then `DeleteObject`. Keep selected resources alive on failed restoration until DC disposal is confirmed. |
| Stock font, system brush, module handle, previous selection | Borrowed. Never delete or close. Keep any future owned font alive through child destruction. |
| Edit HWND | Parent owns final destruction. On removal destroy explicitly once while live, retiring its route first. |

480 × 640 costs 614,400 bytes at 16 bpp or 1,228,800 at 32 bpp before
driver overhead. Query depth and planes. Budget at most one VGA buffer
per demo, release before resizing, and prefer direct paint under pressure.
128 MB is shared system RAM. Avoid per-widget bitmaps, per-frame UTF-16
conversion and per-paint allocation. Reuse queues, frame vectors and a
small palette of brushes. Reserve fallibly where possible. Infallible
`alloc` exhaustion can still abort. Measure allocation high water, handle
balance, paint count, dirty pixels and input-to-paint ticks. Check the
idle loop sleeps. Set latency targets from iPAQ measurements.

## Native editing and software input panel

Use one persistent single-line Unicode `EDIT` child keyed by `"name"`,
with border, horizontal auto-scroll, a unique nonrecycled control ID and
`WM_SETFONT`. Reserve its rectangle in layout. Move only on geometry
change. Reveal fully or hide when clipped until native region clipping
is validated. Keep the caret, selection, clipboard and IME native.

- Decode `WM_COMMAND` low-word ID and high-word notification. Validate
  child HWND, ID and current generation. Treat `EN_CHANGE` as a request
  to read on the pump, and track focus via `EN_SETFOCUS/EN_KILLFOCUS`.
  Preserve order with Reset. Coalesce only adjacent changes for that edit.
- Limit the demo to 128 UTF-16 units via `EM_LIMITTEXT` and check model
  writes separately. Reject embedded NUL, line breaks and over-limit
  values. Use `WideCString` for terminated input. Read with
  `GetWindowTextW` into initialized storage with room for an extra unit
  and terminator. Validate count, terminator and length, distinguishing
  empty from ambiguous failures via checked length/readback and native
  error semantics. Reject truncation. Keep incomplete surrogate sequences
  local during editing, retry on change and report invalid input on blur.
  Never silently replace malformed data in the model.
- Track last observed native text and the revision of programmatic writes.
  Skip equal updates. Reset uses `SetWindowTextW` once, verifies readback
  and ignores echoed changes only when the text still matches. Reconcile
  differing notifications. Unrelated updates must leave selection intact.
  Test composition and Reset races before extending to multiline editing.
- Resolve optional `SipGetInfo` and `SipShowIM` by wide name through
  `GetProcAddressW` on borrowed COREDLL. Use checked typed function
  pointers. On focus request show if permitted. Respect locked or already
  visible panels. Hide only a panel opened by this session while it still
  owns activation, honoring user changes. Requery on activation, resize
  and `WM_SETTINGCHANGE`. Zero `SIPINFO`, set `cbSize`, request no IM data
  and read fields only on success. Convert both visible desktop corners
  to client space, intersect with client bounds and reveal the field above
  a docked panel. Check floating panel overlap against `rcSipRect`.
  On absent exports or failed queries keep native editing, manual SIP and
  keyboard access, report degraded capability and never guess a panel
  height. Test actual WM6 shell policy separately on each ROM.

## Background work after the demo

Keep v1 single-threaded. [A1 and S1](audit.md#disposition-of-every-original-finding)
gate a safe worker API. Establish ROM publication guarantees and recoverable
synchronization failures before relying on shared queues. SDK channel
availability alone does not establish either.

Later give workers only a bounded `Sender<M: Send + 'static>` tied to a
run generation. Publish owned results through a reviewed synchronized
FIFO and signal a CE event included in the pump wait set. No shared UI
state, cross-thread `SendMessageW`, raw pointer messages or worker HWNDs.
Return full/closed with ownership. Serialize enqueue, signal and rollback
on signal failure, and reset the manual event only under the same queue
lock when empty. Drain a bounded batch outside the lock. On shutdown
close admission, cancel workers cooperatively, discard late generations
and keep the event alive until all senders release it. Never block the
pump on join. Test signal/reset failure, full queue, simultaneous close,
lost wakes, late results and bounded shutdown before enabling this path.

## Binding inventory and evidence

Reviewed checkout `2fc411d11dc03d31d9c5e45dd8d02fa40435351b3dad1326acfc89c3f32c288f`,
running SDK container `2ce2dba28812` (dev image prefix `8b803c329529`,
rustc 1.100.1 `20ddd0171`). Inspected the installed
`/opt/wince/arm-wince-mingw32ce` headers and archives read-only.
Used the [audit header configuration](audit.md#layout-and-signature-checks)
with Clang 16, ARMv5TE, short wchar, Unicode and `_WIN32_WCE=0x502`,
preprocessed `windows.h` and `sipapi.h`, and checked callable names with
`arm-wince-mingw32ce-nm`. These open-source headers approximate CE.
A declaration, archive thunk, linked import and successful ROM call are
four different observations.

**Reuse.** [window.rs](../crates/wince-sys/src/window.rs) supplies
WNDPROC, WNDCLASSW, MSG, POINT, RECT, class registration, window creation,
default processing, destruction, show/update, client geometry, MoveWindow,
SetFocus, SendMessageW, stock objects, system brushes and the existing
GetMessage/Translate/Dispatch/PostQuit path. Existing
`target/wince/inspection/dialog-wince.exe.txt` shows COREDLL imports for
registration, creation, dispatch, focus, stock objects and destruction.
`dialog-wince.callbacks.txt` shows the aligned adapter. Neither demonstrates
the proposed paint or edit path. Reuse [env.rs](../crates/wince-sys/src/env.rs)
for GetProcAddressW and [sync.rs](../crates/wince-sys/src/sync.rs) for
EventModify-backed event operations.

**Add incrementally to wince-sys.** The function names below have both
header declarations and matching `T` symbols in `lib/libcoredll.a`.
Types, flags and messages are header data. Keep ownership in wince-ui.

| Area and headers | Missing declarations or constants for the design |
| --- | --- |
| Pump, winuser.h | `PeekMessageW`, `MsgWaitForMultipleObjectsEx`, `PM_REMOVE`, `QS_ALLINPUT`, `MWMO_INPUTAVAILABLE`, `WM_QUIT`. Optional fallback `PostMessageW`, `WM_APP`. |
| Paint, winuser.h and wingdi.h | `HDC`, `PAINTSTRUCT`, `BeginPaint`, `EndPaint`, `InvalidateRect`, `GetDC`, `ReleaseDC`, `WM_PAINT`, `WM_ERASEBKGND`, `WS_CLIPCHILDREN`. |
| GDI and text, wingdi.h, windef.h and winuser.h | `SIZE`, `COLORREF`, `GetTextExtentExPointW`, `DrawTextW`, `DT_*` subset, `SelectObject`, `SaveDC`, `RestoreDC`, `IntersectClipRect`, `FillRect`, `CreateSolidBrush`, `DeleteObject`, `SetBkMode`, `SetTextColor`, `GetSysColor`, CE color indices. |
| Buffering, wingdi.h | `HBITMAP`, `GetDeviceCaps`, `CreateCompatibleDC`, `CreateCompatibleBitmap`, `BitBlt`, `SRCCOPY`, `DeleteDC`. |
| Input, winuser.h | `SetCapture`, `GetCapture`, `ReleaseCapture`, `GetFocus`, `GetKeyState`, button down/up, mouse move, capture change, cancel, focus, activation, key, character and virtual-key constants. |
| Edit, winuser.h | `GetWindowTextLengthW`, `GetWindowTextW`, `SetWindowTextW`, `ES_AUTOHSCROLL`, `EN_CHANGE`, `EN_SETFOCUS`, `EN_KILLFOCUS`, `EM_LIMITTEXT`, `EM_GETSEL`, `EM_SETSEL`. |
| SIP, sipapi.h and winuser.h | `SIPINFO`, `SIPF_*`, typed `SipGetInfo` and `SipShowIM` lookups, `ScreenToClient`, `WM_SETTINGCHANGE`, `WM_DISPLAYCHANGE`, `WM_SYSCOLORCHANGE`. |

Clang syntax-only assertions passed for the following byte layouts.
Before use add matching target Rust and C assertions for every field,
including writable outputs, plus signature checks beside
[callbacks.c](../tests/callbacks.c). Compare vendor headers when available.

| Type | Size / alignment | Checked offsets |
| --- | --- | --- |
| PAINTSTRUCT | 64 / 4 | rcPaint 8, rgbReserved 32 |
| SIZE | 8 / 4 | Size and alignment only |
| SIPINFO | 48 / 4 | rcVisibleDesktop 8, rcSipRect 24, pvImData 44 |

Important toolchain distinctions:

- `GetTextExtentPoint32W` expands through `GetTextExtentPointW` to
  `GetTextExtentExPointW`. Import the latter. `WaitMessage` has a
  declaration but no matching COREDLL text symbol here. `GetCurrentThreadId`
  is inline in `kfuncs.h`. Avoid a fabricated import or hardcoded kernel
  address.
- `aygshell.h` and `libaygshell.a` expose `SHSipPreference` and
  `SHSipInfo`. The [linker](../crates/cargo-wince/src/main.rs) supplies
  adapted builtins, COREDLL and WS2 only. Do not add a mandatory shell
  dependency. Investigate optional shell integration if COREDLL behavior
  proves inadequate.
- The [Stage 3.5 runs](compatibility.md#stage-35-verified-native-runs)
  observed incoming SP modulo eight of four on both profiles and passed
  nested callback probes. Each had 144 SDK passes and 14 matching fixtures.
  The tested runner SHA-256 was
  `9b26777848c11eee4a7eb9748c479ca659304ea1a352d6acdccf03e091fdb8e8`.
  This supports adapter reuse only. The later host-check binary and this
  proposed UI have no such runtime result.

## Implementation and acceptance

**Recommended first milestone: one Counter EXE.** Land the following
independently testable slices in order in the same example. Demonstrate
the first clickable screen at 1b. Accept the full milestone only at 1d.

| Slice | Host gate | Native gate |
| --- | --- | --- |
| 1a · Window and direct GDI label | Script class collisions, failure at each setup step, nested close, detach twice, recycled IDs, quit and failed cleanup. Compile-fail attempts to send UI ownership. | Show “Counter”, cover and expose it. Run the private U1 tests below on both profiles before exposing safe controls. |
| 1b · Row, column, container, label and buttons | Golden rectangles for odd widths, padding, alignment, zero/tiny clients and overflow. Test saturation, capture cancellation, hit edges and draw order with fake metrics. | Tap + twice and − once to obtain 1. Drag off and release with no change. Resize, obscure and restore without losing count. |
| 1c · Checkbox, focus, theme and Reset | Test retained keys on reorder, duplicate rejection, removal during press, direction changes, repeat suppression and damage unions. | From 1, check tens and press + to obtain 11. Navigate and activate without a stylus. Reset gives 0 and unchecks. |
| 1d · Native edit and SIP reveal | Simulate nested edit notifications, empty text, NUL, limits, broken pairs, late echoes, coordinate conversion and keyboard occlusion. | Type a Unicode name, change count and verify selection and text survive. Reset clears all three fields once. Verify SIP and keyboard scenarios below. |
| 2 · General scrollable and optional buffering | Test offset clamp, inverse hits, focus reveal, clip stack and injected bitmap, selection and blit failures. | Scroll long content, rotate, compare direct and buffered damage, force fallback and measure on device. |
| 3 · Background delivery | Resolve A1/S1 first. Test queue interleavings and cancellation. | Stress delivery during input, suspend and close on both profiles. Require no lost accepted results before shutdown or access after detach. |

### Native gates and evidence to retain

- **Build and automation.** Extend the explicit host package list in
  [tests/sdk.sh](../tests/sdk.sh) for portable UI tests. Run
  `make test-host`, `make wince-test` and isolated `make check-ce`.
  Register unattended probes such as `ui.lifetime.v1` with stable IDs
  in the [runner and inventory](compatibility.md#adding-cases). Keep
  interactive cases in the demo. Retain the supervisor's bounded child
  waits and incremental JSONL. Compare via `make report` against the same
  profile and selection. Require matching outcomes and confirmed cleanup.
- **PE and ABI.** Record revision and dirty state, image ID, compiler,
  build command, EXE SHA-256 and size. Inspect fresh PE32 ARM subsystem 9,
  entry RVA, actual COREDLL imports and absence of unexpected WS2 or shell
  imports in the counter. Inspect ARMv5TE instructions, strict alignment,
  stacked GDI arguments, callback saves, stack restoration, interworking
  and absence of Linux helpers. Repeat nested ABI probes on both ROMs.
- **U1 on both.** Open two roots under one registration, close each first
  in turn, reopen and repeat 100 cycles. Force child failure, nested
  close during synchronous dispatch, destruction during initialization,
  queued input after close and quit with code 7. Require one detach per
  attached root, no duplicate destruction or callback into retired state,
  no blocked sent-only wake and correct quit code. Check class can register
  again after clean shutdown. Count owned HWNDs, DCs, brushes and bitmaps
  against warm baseline after every cycle. Any outstanding ownership or
  unexplained growth fails. Test quarantine separately in a disposable child.
- **CERF first.** Device Emulator 2008 VGA, PXA270, 128 MB, WM6 Professional
  CE 5.2.1235, guest additions disabled. Run each slice and U1. Exercise
  both orientations, tiny clients, focus loss and repeated SIP open/close.
  Verify accented and non-Latin text by readback, caret visibility, no
  paint over the child and no stale pixels. Exercise unavailable SIP via
  fault injection and label it separately from actual ROM behavior.
- **Physical acceptance.** Repeat with the identified EXE on HP iPAQ 214,
  PXA310, WM6 Classic CE 5.2.1711. Record actual ROM and display metrics.
  Verify real stylus edges, D-pad codes, shell-owned buttons, keyboard
  access, focus return, SIP placement and suspend/resume during edit and
  capture. Compare 100 interactions for missed or duplicate actions,
  record median and worst paint latency and verify idle paint counts stop.
  Require usable text entry and no obscured focused field on each profile.
  Preserve screenshots, traces, manual interventions, failures and skips.

Report implementation, host case counts, linkage, emulator and physical
results separately. Stage 4.1 supplies design and header evidence only.
All implementation and execution gates remain pending.

**Open decisions.** Do the ROMs honor the proposed wait flags and deliver
the expected capture and destruction notifications? Which SIP policy,
font metrics and hardware key mappings are effective on each? Does direct
paint flicker enough to justify the extra surface? Resolve these with
1a–1d observations. Keep vendor r9 rules and interlocked ordering open
independently of demo success.
