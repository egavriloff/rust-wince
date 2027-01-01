use super::{layout::*, *};
use alloc::{boxed::Box, collections::VecDeque, rc::Rc};
use core::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use wince::ffi::WideCString;
use wince_sys::{coredll::GetLastError, gdi::*, types::*, window::*};
mod edit;
mod gdi;
mod pump;
pub use gdi::Painter;
use gdi::{Palette, Scene};

fn fail(op: &'static str) -> UiError {
    UiError::Native(op, None)
}
fn last(op: &'static str) -> UiError {
    // Called immediately on the same thread before any cleanup.
    UiError::Native(op, Some(unsafe { GetLastError() }))
}
fn check(value: i32, op: &'static str) -> Result<()> {
    if value == 0 { Err(fail(op)) } else { Ok(()) }
}
fn wide(s: &str) -> Result<WideCString> {
    WideCString::new(s).ok_or(UiError::InvalidText)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Creating,
    Live,
    Closing,
    Detached,
}
#[derive(Clone, Copy)]
struct Event {
    msg: UINT,
    w: WPARAM,
    l: LPARAM,
}
struct Route {
    hwnd: Cell<HWND>,
    phase: Cell<Phase>,
    close: Cell<bool>,
    fault: Cell<Option<UiError>>,
    queue: RefCell<VecDeque<Event>>,
}
impl Route {
    fn new() -> Self {
        Self {
            hwnd: Cell::new(null_mut()),
            phase: Cell::new(Phase::Creating),
            close: Cell::new(false),
            fault: Cell::new(None),
            queue: RefCell::new(VecDeque::with_capacity(64)),
        }
    }
    fn attach(&self, hwnd: HWND) {
        self.hwnd.set(hwnd);
        self.phase.set(Phase::Live);
    }
    fn begin_close(&self) -> Option<HWND> {
        let hwnd = self.live().ok()?;
        self.phase.set(Phase::Closing);
        Some(hwnd)
    }
    fn detach(&self) {
        self.hwnd.set(null_mut());
        self.phase.set(Phase::Detached);
        self.close.set(true);
    }
    fn live(&self) -> Result<HWND> {
        if self.phase.get() != Phase::Live {
            return Err(fail("window detached"));
        }
        Ok(self.hwnd.get())
    }
    fn enqueue(&self, event: Event) {
        if self.phase.get() != Phase::Live || self.close.get() {
            return;
        }
        let mut q = self.queue.borrow_mut();
        if matches!(event.msg, WM_MOUSEMOVE | WM_SIZE)
            && q.back().is_some_and(|e| e.msg == event.msg)
        {
            q.pop_back();
        }
        if q.len() == 64 {
            self.fault.set(Some(UiError::QueueFull))
        } else {
            q.push_back(event)
        }
    }
}
struct Bridge {
    route: Route,
    scene: RefCell<Option<Rc<Scene>>>,
    painting: Cell<bool>,
    repaint: Cell<bool>,
    palette: Palette,
    theme: Theme,
}
impl Bridge {
    fn new(theme: Theme) -> Result<Self> {
        Ok(Self {
            route: Route::new(),
            scene: RefCell::new(None),
            painting: Cell::new(false),
            repaint: Cell::new(false),
            palette: Palette::new(theme)?,
            theme,
        })
    }
    fn live(&self) -> Result<HWND> {
        self.route.live()
    }
}
// One isolated bridge per run. It is never rebound to a second HWND. TLS
// never contains a reference to the caller's stack or generic application.
wince::thread_local! {
    static ROOT: RefCell<Option<Rc<Bridge>>> = RefCell::new(None);
}
#[cfg(target_arch = "arm")]
#[unsafe(naked)]
unsafe extern "system" fn window_proc(_: HWND, _: UINT, _: WPARAM, _: LPARAM) -> LRESULT {
    wince_runtime::arm_callback!(window_proc_body)
}
#[cfg(not(target_arch = "arm"))]
use window_proc_body as window_proc;

unsafe extern "system" fn window_proc_body(hwnd: HWND, msg: UINT, w: WPARAM, l: LPARAM) -> LRESULT {
    let root = ROOT
        .try_with(|r| r.try_borrow().ok()?.clone())
        .ok()
        .flatten();
    if let Some(b) = root.filter(|b| b.route.hwnd.get() == hwnd && !hwnd.is_null()) {
        if msg == WM_DESTROY {
            b.route.detach();
            return 0;
        }
        if msg == WM_CLOSE || (msg == WM_COMMAND && w == IDOK && l == 0) {
            b.route.close.set(true);
            return 0;
        }
        if b.route.phase.get() == Phase::Live {
            match msg {
                WM_PAINT => {
                    if let Err(e) = b.paint(hwnd) {
                        b.route.fault.set(Some(e))
                    }
                    return 0;
                }
                WM_ERASEBKGND => return 1,
                WM_SIZE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_ACTIVATE | WM_CANCELMODE
                | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_SETFOCUS | WM_COMMAND | WM_LBUTTONDOWN
                | WM_LBUTTONUP | WM_MOUSEMOVE | WM_KEYDOWN | WM_KEYUP => {
                    // Only retain scalar data. WM_SETTINGCHANGE may carry a temporary pointer.
                    b.route.enqueue(Event {
                        msg,
                        w,
                        l: if msg == WM_SETTINGCHANGE { 0 } else { l },
                    });
                    if !matches!(
                        msg,
                        WM_ACTIVATE | WM_CANCELMODE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE
                    ) {
                        return 0;
                    }
                }
                _ => {}
            }
        }
    }
    // Unknown and pre-attachment messages must retain CE default behavior.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// Run one root on the application's entry thread. Owns the entire message
/// queue until close. Hooks must not pump messages or open modal dialogs.
/// A cleanup error is fatal. Exit the process instead of starting another run.
pub fn run<S, M: Clone + 'static>(
    settings: Settings,
    model: S,
    update: fn(&mut S, M) -> Action,
    view: fn(&S) -> Element<M>,
) -> Result<()> {
    run_with_hooks(
        settings,
        model,
        update,
        view,
        Hooks {
            interval_ms: |_| None,
            poll: |_| None,
        },
    )
}

/// Run one root with cooperative UI-thread polling between native messages.
pub fn run_with_hooks<S, M: Clone + 'static>(
    settings: Settings,
    model: S,
    update: fn(&mut S, M) -> Action,
    view: fn(&S) -> Element<M>,
    hooks: Hooks<S>,
) -> Result<()> {
    let name = wide("RustWinceUiRoot")?;
    let title = wide(settings.title)?;
    let b = Rc::new(Bridge::new(settings.theme)?);
    ROOT.try_with(|r| {
        let mut slot = r.try_borrow_mut().map_err(|_| UiError::Busy)?;
        if slot.is_some() {
            return Err(UiError::Busy);
        }
        *slot = Some(b.clone());
        Ok(())
    })
    .map_err(|_| UiError::Busy)??;
    // The class and strings outlive all windows. The application and any
    // callbacks own independent Rc references. No TLS borrow spans a CE call.
    let mut registered = false;
    let mut cleanup = None;
    unsafe {
        let module = GetModuleHandleW(null());
        let result = (|| {
            if module.is_null() {
                return Err(last("module"));
            }
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: module,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: name.as_ptr(),
            };
            if RegisterClassW(&class) == 0 {
                return Err(last("register class"));
            }
            registered = true;
            let hwnd = CreateWindowExW(
                0,
                name.as_ptr(),
                title.as_ptr(),
                WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                null_mut(),
                null_mut(),
                module,
                null_mut(),
            );
            if hwnd.is_null() {
                return Err(last("create window"));
            }
            b.route.attach(hwnd);
            pump::start(&b, module, model, update, view, hooks)
        })();
        if let Some(hwnd) = b.route.begin_close() {
            if GetCapture() == hwnd && ReleaseCapture() == 0 {
                cleanup = Some(last("release capture"))
            }
            if b.route.hwnd.get() == hwnd {
                if DestroyWindow(hwnd) == 0 {
                    cleanup = Some(last("destroy window"))
                } else {
                    if b.route.phase.get() != Phase::Detached {
                        cleanup = Some(fail("missing WM_DESTROY"))
                    }
                    b.route.detach();
                }
            }
        }
        if registered
            && (!b.route.hwnd.get().is_null() || UnregisterClassW(name.as_ptr(), module) == 0)
        {
            // Leave the inert bridge and stable class storage quarantined.
            let error = cleanup.unwrap_or_else(|| last("unregister class"));
            core::mem::forget(name);
            return Err(UiError::Cleanup(
                result.err().map(Box::new),
                Box::new(error),
            ));
        }
        let removed = ROOT.try_with(|r| r.borrow_mut().take()).ok().flatten();
        drop(removed);
        match Rc::try_unwrap(b) {
            Ok(mut b) => {
                if !b.palette.clear() {
                    cleanup = Some(fail("delete GDI objects"))
                }
            }
            Err(_) => cleanup = Some(fail("callback still active")),
        }
        match cleanup {
            Some(op) => Err(UiError::Cleanup(result.err().map(Box::new), Box::new(op))),
            None => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_close_and_unsolicited_destruction() {
        let hwnd = core::ptr::dangling_mut();
        let route = Route::new();
        assert_eq!(route.begin_close(), None);
        route.attach(hwnd);
        route.close.set(true);
        assert_eq!(route.begin_close(), Some(hwnd));
        assert_eq!(route.begin_close(), None);
        route.detach();
        route.detach();
        assert!(route.live().is_err());
        let next = Route::new();
        next.attach(hwnd);
        route.detach();
        assert_eq!(next.live(), Ok(hwnd));
        next.detach();
        assert_eq!(next.begin_close(), None);
    }
    #[test]
    fn overflow_cannot_lose_close() {
        let route = Route::new();
        route.attach(core::ptr::dangling_mut());
        for l in 0..100 {
            route.enqueue(Event {
                msg: WM_MOUSEMOVE,
                w: 0,
                l,
            })
        }
        assert_eq!(route.queue.borrow().len(), 1);
        assert_eq!(route.queue.borrow()[0].l, 99);
        for l in 0..64 {
            route.enqueue(Event {
                msg: WM_COMMAND,
                w: 0,
                l,
            })
        }
        assert_eq!(route.fault.take(), Some(UiError::QueueFull));
        route.detach();
        route.enqueue(Event {
            msg: WM_COMMAND,
            w: 1,
            l: 0,
        });
        assert!(route.close.get());
        assert_eq!(route.fault.take(), None);
    }
}
