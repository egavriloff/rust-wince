use super::*;
use wince_sys::{coredll::SetLastError, env::GetProcAddressW};

pub(super) struct Edit {
    pub hwnd: HWND,
    pub id: Id,
    pub number: usize,
    pub value: Vec<u16>,
    pub rect: Option<Rect>,
}
impl Edit {
    pub fn create(
        b: &Bridge,
        module: HINSTANCE,
        id: Id,
        number: usize,
        password: bool,
    ) -> Result<Self> {
        let class = wide("EDIT")?;
        // The parent owns this child even on partial setup. IDs fit the
        // low command word and are never recycled within a run.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                WS_CHILD
                    | WS_TABSTOP
                    | WS_BORDER
                    | ES_AUTOHSCROLL
                    | if password { ES_PASSWORD } else { 0 },
                0,
                0,
                1,
                1,
                b.live()?,
                number as HMENU,
                module,
                null_mut(),
            );
            if hwnd.is_null() {
                return Err(last("create EDIT"));
            }
            b.live()?;
            SendMessageW(hwnd, EM_LIMITTEXT, 128, 0);
            b.live()?;
            SendMessageW(hwnd, WM_SETFONT, b.palette.font as usize, 0);
            b.live()?;
            Ok(Self {
                hwnd,
                id,
                number,
                value: Vec::new(),
                rect: None,
            })
        }
    }
    pub fn read(&self, b: &Bridge) -> Result<Vec<u16>> {
        let mut buf = [0u16; 130];
        // An empty string and failure both return zero. Clear last error
        // separately for both calls and validate count and terminator.
        unsafe {
            b.live()?;
            SetLastError(0);
            let len = GetWindowTextLengthW(self.hwnd);
            if len < 0 || (len == 0 && GetLastError() != 0) {
                return Err(last("edit length"));
            }
            b.live()?;
            SetLastError(0);
            let n = GetWindowTextW(self.hwnd, buf.as_mut_ptr(), 130);
            if n == 0 && GetLastError() != 0 {
                return Err(last("edit read"));
            }
            if n != len || !(0..=128).contains(&n) || buf[n as usize] != 0 {
                return Err(UiError::InvalidText);
            }
            Ok(buf[..n as usize].to_vec())
        }
    }
    pub fn write(&mut self, b: &Bridge, text: &[u16]) -> Result<()> {
        if self.value == text {
            return Ok(());
        }
        let mut terminated = text.to_vec();
        terminated.push(0);
        // Validated single-line UTF-16. SetWindowText copies synchronously.
        b.live()?;
        if unsafe { SetWindowTextW(self.hwnd, terminated.as_ptr()) } == 0 {
            return Err(last("edit write"));
        }
        self.value = self.read(b)?;
        if self.value != text {
            return Err(UiError::InvalidText);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Sip {
    get: Option<SipGetInfo>,
    show: Option<SipShowIM>,
    opened: bool,
}
impl Sip {
    pub fn new() -> Result<Self> {
        let mut sip = Self::default();
        // COREDLL remains loaded for the process. Resolve only these exact
        // sipapi.h signatures and never call a null address.
        unsafe {
            let module = GetModuleHandleW(wide("coredll.dll")?.as_ptr());
            if !module.is_null() {
                let get = GetProcAddressW(module, wide("SipGetInfo")?.as_ptr());
                let show = GetProcAddressW(module, wide("SipShowIM")?.as_ptr());
                if !get.is_null() {
                    sip.get = Some(core::mem::transmute::<LPVOID, SipGetInfo>(get))
                }
                if !show.is_null() {
                    sip.show = Some(core::mem::transmute::<LPVOID, SipShowIM>(show))
                }
            }
        }
        Ok(sip)
    }
    fn info(&self) -> Option<SIPINFO> {
        let mut info = SIPINFO {
            cbSize: size_of::<SIPINFO>() as u32,
            ..Default::default()
        };
        // No IM-specific payload. Read outputs only on success.
        (unsafe { (self.get?)(&mut info) } != 0).then_some(info)
    }
    pub fn request(&mut self, on: bool) {
        if let (Some(show), Some(info)) = (self.show, self.info()) {
            let visible = info.fdwFlags & SIPF_ON != 0;
            if info.fdwFlags & SIPF_LOCKED == 0 && visible != on && (on || self.opened) {
                // Optional capability. Failure leaves manual SIP control intact.
                self.opened = unsafe { show(on as u32) } != 0 && on;
            }
        }
        if !on {
            self.opened = false
        }
    }
    pub fn relinquish(&mut self) {
        self.opened = false
    }
    pub fn viewport(&mut self, b: &Bridge) -> Result<Rect> {
        let mut rect = RECT::default();
        // GetClientRect initializes a caller-owned RECT on success.
        if unsafe { GetClientRect(b.live()?, &mut rect) } == 0 {
            return Err(last("client rect"));
        }
        let client = Rect {
            x: 0,
            y: 0,
            w: rect.right.clamp(0, 65535),
            h: rect.bottom.clamp(0, 65535),
        };
        let mut work = RECT::default();
        // SPI_GETWORKAREA queries the shell without changing any settings.
        let work = if unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0)
        } != 0
        {
            screen_rect(b, work)?
        } else {
            None
        };
        let mut desktop = None;
        let mut panel = None;
        if let Some(info) = self.info() {
            if info.fdwFlags & SIPF_ON != 0 {
                desktop = screen_rect(b, info.rcVisibleDesktop)?;
                panel = screen_rect(b, info.rcSipRect)?;
            } else {
                self.opened = false;
            }
        }
        Ok(crate::layout::usable_client(
            client,
            work,
            desktop,
            panel,
            b.theme.bottom_clearance,
        ))
    }
}

fn screen_rect(b: &Bridge, rect: RECT) -> Result<Option<Rect>> {
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut end = POINT {
        x: rect.right,
        y: rect.bottom,
    };
    if end.x <= origin.x || end.y <= origin.y {
        return Ok(None);
    }
    // Both endpoints are converted using the same live root as hit testing.
    unsafe {
        if ScreenToClient(b.live()?, &mut origin) == 0 || ScreenToClient(b.live()?, &mut end) == 0 {
            return Ok(None);
        }
    }
    let w = end.x.saturating_sub(origin.x);
    let h = end.y.saturating_sub(origin.y);
    // Keep coordinate arithmetic bounded even if a ROM returns bad geometry.
    Ok((w > 0
        && h > 0
        && [origin.x, origin.y, end.x, end.y]
            .iter()
            .all(|v| (-65535..=65535).contains(v)))
    .then_some(Rect {
        x: origin.x,
        y: origin.y,
        w,
        h,
    }))
}
