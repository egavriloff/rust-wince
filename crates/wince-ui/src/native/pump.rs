use super::*;
use edit::{Edit, Sip};
use wince_sys::thread::{INFINITE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};

struct Pump<'a, S, M> {
    b: &'a Bridge,
    module: HINSTANCE,
    model: S,
    update: fn(&mut S, M) -> Action,
    view: fn(&S) -> Element<M>,
    frame: Frame<M>,
    hooks: Hooks<S>,
    canvas_down: Option<(Id, i32, i32)>,
    input: Input,
    edit: Option<Edit>,
    number: u16,
    sip: Sip,
    viewport: Rect,
    offset: i32,
    active: bool,
    hide_after_capture: bool,
}

pub(super) fn start<S, M: Clone>(
    b: &Bridge,
    module: HINSTANCE,
    model: S,
    update: fn(&mut S, M) -> Action,
    view: fn(&S) -> Element<M>,
    hooks: Hooks<S>,
) -> Result<()> {
    let mut sip = Sip::new()?;
    let viewport = sip.viewport(b)?;
    let frame = b.layout(view(&model), viewport)?;
    let mut pump = Pump {
        b,
        module,
        model,
        update,
        view,
        frame,
        hooks,
        canvas_down: None,
        input: Input::default(),
        edit: None,
        number: 100,
        sip,
        viewport,
        offset: 0,
        active: true,
        hide_after_capture: false,
    };
    pump.reconcile()?;
    pump.input.focus = pump.frame.next(None, false);
    pump.publish()?;
    // Initial exposure may synchronously enter the callback.
    unsafe {
        ShowWindow(b.live()?, SW_SHOW);
    }
    let result = pump.dispatch();
    if pump.active {
        pump.sip.request(false)
    }
    result
}
impl<S, M: Clone> Pump<'_, S, M> {
    fn dispatch(&mut self) -> Result<()> {
        loop {
            if let Some(e) = self.b.route.fault.take() {
                return Err(e);
            }
            if self.b.route.close.get() {
                return Ok(());
            }
            if self.b.repaint.replace(false) {
                // A nested paint validated its region without drawing.
                self.b.scene.take();
                self.publish()?
            }
            if self.hide_after_capture && self.input.armed.is_none() {
                self.hide_after_capture = false;
                if self.active {
                    self.sip.request(false);
                    self.refresh(Action::None)?;
                }
                continue;
            }
            // Process copied events in order. Never hold the queue borrow
            // while calling application or CE code.
            let event = self.b.route.queue.borrow_mut().pop_front();
            if let Some(event) = event {
                self.event(event)?;
                continue;
            }
            // Peek itself dispatches synchronous messages. Check work again
            // before sleeping. Null HWND includes the native edit's queue.
            unsafe {
                let mut m: MSG = core::mem::zeroed();
                if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if m.message == WM_QUIT {
                        return if m.wParam == 0 {
                            Ok(())
                        } else {
                            Err(UiError::Quit(m.wParam as i32))
                        };
                    }
                    if self.b.route.close.get() {
                        continue;
                    }
                    if matches!(m.message, WM_KEYDOWN | WM_KEYUP)
                        && (m.hwnd == self.b.live()?
                            || self.edit.as_ref().is_some_and(|e| m.hwnd == e.hwnd))
                        && (matches!(m.wParam, VK_TAB | VK_RETURN)
                            || (m.hwnd == self.b.live()?
                                && matches!(
                                    m.wParam,
                                    VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_SPACE
                                )))
                    {
                        self.b.route.enqueue(Event {
                            msg: m.message,
                            w: m.wParam,
                            l: m.lParam,
                        });
                    } else {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    continue;
                }
                if self.b.route.close.get()
                    || self.b.repaint.get()
                    || !self.b.route.queue.borrow().is_empty()
                {
                    continue;
                }
                if let Some(e) = self.b.route.fault.take() {
                    return Err(e);
                }
                match MsgWaitForMultipleObjectsEx(
                    0,
                    null(),
                    (self.hooks.interval_ms)(&self.model).unwrap_or(INFINITE),
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                ) {
                    WAIT_OBJECT_0 => {}
                    WAIT_TIMEOUT => {
                        if let Some(action) = (self.hooks.poll)(&mut self.model) {
                            if matches!(action, Action::Close) {
                                return Ok(());
                            }
                            self.refresh(action)?;
                        }
                    }
                    WAIT_FAILED => return Err(last("queue wait")),
                    _ => return Err(fail("queue wait")),
                }
            }
        }
    }
    fn reconcile(&mut self) -> Result<()> {
        let target = self
            .frame
            .nodes
            .iter()
            .find(|n| matches!(n.kind, Kind::Edit | Kind::Password));
        if self
            .edit
            .as_ref()
            .is_some_and(|e| Some(e.id) != target.map(|n| n.id))
        {
            if let Some(old) = self.edit.take() {
                self.b.live()?;
                // Remove the route before synchronous destruction. The parent
                // still owns the child if destruction fails.
                if unsafe { DestroyWindow(old.hwnd) } == 0 {
                    return Err(last("remove EDIT"));
                }
            }
        }
        if let Some(n) = target {
            if self.edit.is_none() {
                self.number = self.number.checked_add(1).ok_or(UiError::InvalidView)?;
                self.edit = Some(Edit::create(
                    self.b,
                    self.module,
                    n.id,
                    self.number as usize,
                    n.kind == Kind::Password,
                )?);
            }
            if let Some(e) = &mut self.edit {
                e.write(self.b, &n.text)?
            }
        }
        Ok(())
    }
    fn publish(&mut self) -> Result<()> {
        let max = self
            .frame
            .nodes
            .iter()
            .map(|n| n.rect.y + n.rect.h)
            .max()
            .unwrap_or(0);
        let h = self.viewport.h;
        if let Some(i) = self.input.focus.and_then(|id| self.frame.index(id)) {
            let r = self.frame.nodes[i].rect;
            self.offset = self.offset.max(r.y + r.h - h).min(r.y);
        }
        self.offset = self.offset.clamp(0, (max - h).max(0));
        let scene = Rc::new(Scene {
            nodes: self.frame.nodes.clone(),
            input: self.input,
            offset: self.offset,
            viewport: self.viewport,
        });
        let old = self.b.scene.replace(Some(scene.clone()));
        // Child geometry follows the same transform as hit testing. Keep a
        // partially clipped edit hidden instead of painting over it.
        unsafe {
            if let Some(e) = &mut self.edit {
                let r = self.frame.nodes[self.frame.index(e.id).ok_or(UiError::InvalidView)?].rect;
                let r = Rect {
                    x: self.viewport.x + r.x,
                    y: self.viewport.y + r.y - self.offset,
                    ..r
                };
                let visible = r.w > 0 && r.h > 0 && r.intersect(self.viewport) == r;
                if visible && e.rect != Some(r) {
                    self.b.live()?;
                    if MoveWindow(e.hwnd, r.x, r.y, r.w, r.h, TRUE) == 0 {
                        return Err(last("move EDIT"));
                    }
                    self.b.live()?;
                    if e.rect.is_none() {
                        ShowWindow(e.hwnd, SW_SHOW);
                    }
                    e.rect = Some(r)
                } else if !visible && e.rect.take().is_some() {
                    self.b.live()?;
                    ShowWindow(e.hwnd, SW_HIDE);
                }
            }
            let dirty;
            let rect = if let Some(old) =
                old.filter(|o| o.viewport == scene.viewport && o.offset == scene.offset)
            {
                let Some(area) = scene.damage(&old) else {
                    return Ok(());
                };
                dirty = area.raw();
                &dirty as *const RECT
            } else {
                null()
            };
            if InvalidateRect(self.b.live()?, rect, FALSE) == 0 {
                return Err(last("invalidate"));
            }
        }
        Ok(())
    }
    fn focus(&mut self, id: Id) -> Result<()> {
        self.input.focus = Some(id);
        self.publish()?;
        let hwnd = if let Some(e) = self.edit.as_ref().filter(|e| e.id == id) {
            if e.rect.is_none() {
                return Ok(());
            }
            e.hwnd
        } else {
            self.b.live()?
        };
        // SetFocus returns the previous owner, including null on success.
        unsafe {
            self.b.live()?;
            SetFocus(hwnd);
            self.b.live()?;
            if GetFocus() != hwnd {
                self.input.cancel();
                self.canvas_down = None;
                self.input.focus = None;
                self.publish()?
            }
        }
        Ok(())
    }
    fn cancel(&mut self) -> Result<()> {
        self.input.cancel();
        self.canvas_down = None;
        // Clear armed state before releasing capture. Release may reenter.
        unsafe {
            if GetCapture() == self.b.live()? && ReleaseCapture() == 0 {
                return Err(last("release capture"));
            }
        }
        Ok(())
    }
    fn refresh(&mut self, action: Action) -> Result<()> {
        self.cancel()?;
        self.viewport = self.sip.viewport(self.b)?;
        let frame = self.b.layout((self.view)(&self.model), self.viewport)?;
        let retained = self.input.focus.filter(|id| {
            let Some(i) = self.frame.index(*id) else {
                return false;
            };
            frame.index(*id).is_some_and(|j| {
                core::mem::discriminant(&frame.nodes[j].kind)
                    == core::mem::discriminant(&self.frame.nodes[i].kind)
            })
        });
        self.frame = frame;
        self.reconcile()?;
        if let Action::Focus(key) = action {
            let id = Id::Key(key);
            self.frame.index(id).ok_or(UiError::InvalidView)?;
            return self.focus(id);
        }
        if self.input.focus.is_some() && retained.is_none() {
            self.input.focus = None;
            if let Some(id) = self.frame.next(None, false) {
                return self.focus(id);
            }
        }
        self.publish()
    }
    fn message(&mut self, msg: M) -> Result<()> {
        let action = (self.update)(&mut self.model, msg);
        if matches!(action, Action::Close) {
            self.b.route.close.set(true);
            Ok(())
        } else {
            self.refresh(action)
        }
    }
    fn command(&mut self, w: usize, l: isize) -> Result<()> {
        let Some(e) = &mut self.edit else {
            return Ok(());
        };
        if e.hwnd != l as HWND || e.number != w & 0xffff {
            return Ok(());
        }
        match w >> 16 {
            EN_SETFOCUS => {
                self.input.focus = Some(e.id);
                self.hide_after_capture = false;
                self.sip.request(true);
                self.refresh(Action::None)
            }
            EN_KILLFOCUS => {
                if String::from_utf16(&e.read(self.b)?).is_err() {
                    return Err(UiError::InvalidText);
                }
                // Moving the SIP while a button is armed can move its hit box
                // between down and up, cancelling the first tap after typing.
                if self.input.armed.is_some() {
                    self.hide_after_capture = true;
                    return Ok(());
                }
                if self.active {
                    self.sip.request(false)
                }
                self.refresh(Action::None)
            }
            EN_CHANGE => {
                let value = e.read(self.b)?;
                if value == e.value {
                    return Ok(());
                }
                let Ok(text) = String::from_utf16(&value) else {
                    return Ok(());
                };
                e.value = value;
                let i = self.frame.index(e.id).ok_or(UiError::InvalidView)?;
                let Handler::Change(make) = self.frame.handlers[i] else {
                    return Err(UiError::InvalidView);
                };
                self.message(make(text))
            }
            _ => Ok(()),
        }
    }
    fn event(&mut self, Event { msg, w, l }: Event) -> Result<()> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        let hit = if self.viewport.contains(x, y) {
            self.frame
                .hit(x - self.viewport.x, y - self.viewport.y + self.offset)
        } else {
            None
        };
        let before = self.input;
        let mut clicked = None;
        match msg {
            WM_SIZE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE => return self.refresh(Action::None),
            WM_COMMAND => return self.command(w, l),
            WM_ACTIVATE => {
                self.active = w & 0xffff != 0;
                if !self.active {
                    self.sip.relinquish();
                    self.cancel()?
                }
            }
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS => self.cancel()?,
            WM_LBUTTONDOWN => {
                if let Some(id) = hit {
                    self.cancel()?;
                    self.focus(id)?;
                    if self.input.focus == Some(id) {
                        // Only the root captures. Verify actual ownership.
                        unsafe {
                            SetCapture(self.b.live()?);
                            if GetCapture() == self.b.live()? {
                                self.input.press(id, None);
                                if self
                                    .frame
                                    .index(id)
                                    .is_some_and(|i| self.frame.nodes[i].kind == Kind::Canvas)
                                {
                                    self.canvas_down = Some((id, x, y));
                                }
                            }
                        }
                    }
                }
            }
            WM_MOUSEMOVE if self.input.key.is_none() && self.input.armed.is_some() => {
                self.input.inside = hit == self.input.armed
            }
            WM_LBUTTONUP if self.input.key.is_none() => {
                if unsafe { GetCapture() } == self.b.live()? {
                    if let Some((id, sx, sy)) = self
                        .canvas_down
                        .filter(|(id, _, _)| self.input.armed == Some(*id))
                    {
                        if let Some(i) = self.frame.index(id) {
                            if let Handler::Canvas(make) = self.frame.handlers[i] {
                                let rect = self.frame.nodes[i].rect;
                                let event = if (y - sy).abs() >= 10 {
                                    Some(CanvasEvent::Scroll(sy - y))
                                } else if (x - sx).abs() < 12 && hit == Some(id) {
                                    Some(CanvasEvent::Tap {
                                        x: x - self.viewport.x - rect.x,
                                        y: y - self.viewport.y + self.offset - rect.y,
                                    })
                                } else {
                                    None
                                };
                                if let Some(event) = event {
                                    return self.message(make(event));
                                }
                            }
                        }
                    }
                    clicked = self.input.release(hit, None)
                }
                self.cancel()?;
            }
            WM_KEYDOWN
                if w == VK_RETURN
                    && self
                        .edit
                        .as_ref()
                        .is_some_and(|e| Some(e.id) == self.input.focus) =>
            {
                if l & (1 << 30) == 0 {
                    if let Some(id) = self.frame.next(self.input.focus, false) {
                        return self.focus(id);
                    }
                }
            }
            WM_KEYDOWN if matches!(w, VK_UP | VK_DOWN) => {
                if let Some(i) = self.input.focus.and_then(|id| self.frame.index(id)) {
                    if let Handler::Canvas(make) = self.frame.handlers[i] {
                        return self.message(make(CanvasEvent::Scroll(if w == VK_UP {
                            -80
                        } else {
                            80
                        })));
                    }
                }
                self.cancel()?;
                if let Some(id) = self.frame.next(self.input.focus, w == VK_UP) {
                    return self.focus(id);
                }
            }
            WM_KEYDOWN if matches!(w, VK_TAB | VK_LEFT | VK_RIGHT) => {
                self.cancel()?;
                let back = matches!(w, VK_LEFT | VK_UP)
                    || (w == VK_TAB && unsafe { GetKeyState(VK_SHIFT) } < 0);
                if let Some(id) = self.frame.next(self.input.focus, back) {
                    return self.focus(id);
                }
            }
            WM_KEYDOWN
                if matches!(w, VK_RETURN | VK_SPACE)
                    && self.input.armed.is_none()
                    && l & (1 << 30) == 0 =>
            {
                if let Some(id) = self.input.focus {
                    self.input.press(id, Some(w))
                }
            }
            WM_KEYUP => clicked = self.input.release(self.input.focus, Some(w)),
            _ => {}
        }
        if let Some(m) = clicked.and_then(|id| self.frame.activate(id)) {
            return self.message(m);
        }
        if self.input != before {
            self.publish()?
        }
        Ok(())
    }
}
