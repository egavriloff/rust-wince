use super::*;

impl Color {
    fn raw(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
}
impl Rect {
    pub(super) fn raw(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}
pub(super) struct Palette {
    pub font: HGDIOBJ,
    owns_font: bool,
    brushes: Vec<(Color, HBRUSH)>,
}
impl Palette {
    pub fn new(t: Theme) -> Result<Self> {
        let mut owns_font = false;
        let mut font = null_mut();
        if let Font::Face { name, height } = t.font {
            let mut description = LOGFONTW {
                lfHeight: i32::from(height.max(1)),
                lfCharSet: DEFAULT_CHARSET,
                ..Default::default()
            };
            for (index, unit) in name.encode_utf16().enumerate() {
                if index >= description.lfFaceName.len() - 1 || unit == 0 {
                    return Err(UiError::InvalidText);
                }
                description.lfFaceName[index] = unit;
            }
            // GDI copies the initialized description and returns an owned font.
            font = unsafe { CreateFontIndirectW(&description) };
            owns_font = !font.is_null();
        }
        // Stock objects are borrowed for the process lifetime.
        if font.is_null() {
            let stock = if t.font == Font::System {
                SYSTEM_FONT
            } else {
                DEFAULT_GUI_FONT
            };
            font = unsafe { GetStockObject(stock) };
        }
        if font.is_null() {
            font = unsafe { GetStockObject(SYSTEM_FONT) };
        }
        if font.is_null() {
            return Err(fail("font"));
        }
        let mut palette = Self {
            font,
            owns_font,
            brushes: Vec::with_capacity(7),
        };
        for c in [
            t.surface,
            t.face,
            t.border,
            t.accent,
            t.text,
            t.on_accent,
            t.disabled,
        ] {
            // The palette owns each successful creation, including partial setup.
            let brush = unsafe { CreateSolidBrush(c.raw()) };
            if brush.is_null() {
                return Err(fail("brush"));
            }
            palette.brushes.push((c, brush));
        }
        Ok(palette)
    }
    pub fn clear(&mut self) -> bool {
        // FillRect borrows without selecting. No brush escapes a paint.
        let brushes_ok = self.brushes.drain(..).fold(true, |ok, (_, brush)| unsafe {
            DeleteObject(brush) != 0 && ok
        });
        // The root and its EDIT are gone, and all scoped DCs have been released.
        let font_ok =
            !core::mem::take(&mut self.owns_font) || unsafe { DeleteObject(self.font) != 0 };
        brushes_ok && font_ok
    }

    fn fill(&self, dc: HDC, r: Rect, c: Color) -> Result<()> {
        if r.w <= 0 || r.h <= 0 {
            return Ok(());
        }
        let brush = self
            .brushes
            .iter()
            .find(|(color, _)| *color == c)
            .ok_or(UiError::InvalidView)?
            .1;
        // The paint owns this DC and the stack rectangle lasts through FillRect.
        check(unsafe { FillRect(dc, &r.raw(), brush) }, "FillRect")
    }
    fn border(&self, dc: HDC, r: Rect, c: Color, d: u8) -> Result<()> {
        let w = (d as i32).min(r.w);
        let h = (d as i32).min(r.h);
        for edge in [
            Rect { w, ..r },
            Rect {
                x: r.x + r.w - w,
                w,
                ..r
            },
            Rect { h, ..r },
            Rect {
                y: r.y + r.h - h,
                h,
                ..r
            },
        ] {
            self.fill(dc, edge, c)?
        }
        Ok(())
    }
}
impl Drop for Palette {
    fn drop(&mut self) {
        self.clear();
    }
}

pub(super) struct Scene {
    pub nodes: Rc<Vec<Node>>,
    pub input: Input,
    pub offset: i32,
    pub viewport: Rect,
}
impl Scene {
    // Comparing by paint order also covers replacement, removal and movement.
    fn state(&self, n: &Node) -> (bool, bool) {
        (
            self.input.focus == Some(n.id),
            self.input.armed == Some(n.id) && self.input.inside,
        )
    }
    pub fn damage(&self, old: &Self) -> Option<Rect> {
        let mut dirty: Option<Rect> = None;
        for i in 0..self.nodes.len().max(old.nodes.len()) {
            let a = old.nodes.get(i);
            let b = self.nodes.get(i);
            if a == b && a.map(|n| old.state(n)) == b.map(|n| self.state(n)) {
                continue;
            }
            for n in a.into_iter().chain(b) {
                let r = Rect {
                    x: self.viewport.x + n.rect.x,
                    y: self.viewport.y + n.rect.y - self.offset,
                    ..n.rect
                }
                .intersect(self.viewport);
                if r.w > 0 && r.h > 0 {
                    dirty = Some(dirty.map_or(r, |d| d.union(r)))
                }
            }
        }
        dirty
    }
}
impl Bridge {
    pub fn layout<M>(&self, view: Element<M>, viewport: Rect) -> Result<Frame<M>> {
        let hwnd = self.live()?;
        // Scope the borrowed window DC to measurement. No application callback
        // runs while it is selected. Restore the previous font on all exits.
        unsafe {
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return Err(fail("GetDC"));
            }
            let old = SelectObject(dc, self.palette.font);
            let result = if old.is_null() {
                Err(fail("font selection"))
            } else {
                let result = Frame::build(view, viewport.w, viewport.h, self.theme, |text| {
                    let sample = [77u16];
                    let units = if text.is_empty() { &sample[..] } else { text };
                    let mut size = SIZE::default();
                    check(
                        GetTextExtentExPointW(
                            dc,
                            units.as_ptr(),
                            units.len() as i32,
                            0,
                            null_mut(),
                            null_mut(),
                            &mut size,
                        ),
                        "measure",
                    )?;
                    Ok((if text.is_empty() { 0 } else { size.cx }, size.cy))
                });
                if SelectObject(dc, old).is_null() {
                    Err(fail("restore font"))
                } else {
                    result
                }
            };
            let released = ReleaseDC(hwnd, dc);
            result.and_then(|frame| {
                check(released, "ReleaseDC")?;
                Ok(frame)
            })
        }
    }
    pub fn paint(&self, hwnd: HWND) -> Result<()> {
        // The callback holds an Rc until EndPaint. Never borrow the published
        // scene across a CE call. Nested exposures request a later full redraw.
        let mut ps = PAINTSTRUCT::default();
        let nested = self.painting.replace(true);
        let dc = unsafe { BeginPaint(hwnd, &mut ps) };
        let result = if dc.is_null() {
            Err(fail("BeginPaint"))
        } else {
            let result = if nested {
                self.repaint.set(true);
                Ok(())
            } else {
                let scene = self.scene.borrow().clone();
                self.draw(dc, ps.rcPaint, scene.as_deref())
            };
            let end = unsafe { EndPaint(hwnd, &ps) };
            result.and(check(end, "EndPaint"))
        };
        self.painting.set(nested);
        result
    }
    fn draw(&self, dc: HDC, dirty: RECT, scene: Option<&Scene>) -> Result<()> {
        let t = self.theme;
        let p = &self.palette;
        let damage = Rect {
            x: dirty.left,
            y: dirty.top,
            w: dirty.right - dirty.left,
            h: dirty.bottom - dirty.top,
        };
        p.fill(dc, damage, t.surface)?;
        let Some(s) = scene else { return Ok(()) };
        let clip = damage.intersect(s.viewport);
        if clip.w == 0 || clip.h == 0 {
            return Ok(());
        }
        // SaveDC scopes clipping, borrowed stock font and text attributes.
        // DrawTextW uses an explicit bounded length without DT_MODIFYSTRING.
        unsafe {
            let saved = SaveDC(dc);
            if saved == 0 {
                return Err(fail("SaveDC"));
            }
            let result = (|| {
                check(
                    IntersectClipRect(dc, clip.x, clip.y, clip.x + clip.w, clip.y + clip.h),
                    "clip",
                )?;
                if SelectObject(dc, p.font).is_null() {
                    return Err(fail("select font"));
                }
                check(SetBkMode(dc, TRANSPARENT), "background mode")?;
                for n in s.nodes.iter() {
                    let r = Rect {
                        x: s.viewport.x + n.rect.x,
                        y: s.viewport.y + n.rect.y - s.offset,
                        ..n.rect
                    };
                    let hit = r.intersect(clip);
                    if matches!(n.kind, Kind::Edit | Kind::Password) || hit.w == 0 || hit.h == 0 {
                        continue;
                    }
                    if let Some(draw) = &n.draw {
                        let mut painter = Painter::new(dc, r, hit, p);
                        painter.with_clip(
                            Rect {
                                x: 0,
                                y: 0,
                                w: r.w,
                                h: r.h,
                            },
                            |painter| draw(painter),
                        )?;
                        continue;
                    }
                    let (focused, pressed) = s.state(n);
                    let (bg, fg) = n.colors(t, pressed);
                    let mut text = r;
                    let mut flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
                    if n.kind == Kind::Label && n.centered {
                        flags |= DT_CENTER;
                    }
                    if n.kind != Kind::Label {
                        p.fill(dc, r, bg)?;
                        if focused {
                            p.border(dc, r, t.accent, t.focus_line)?
                        } else if n.kind == Kind::Button {
                            p.border(dc, r, t.border, t.line)?
                        }
                        text = r.inset(t.inset as i32);
                        if let Kind::Check(on) = n.kind {
                            let size = (t.check_size as i32).min(text.h).min(text.w);
                            let square = Rect {
                                x: text.x,
                                y: r.y + (r.h - size) / 2,
                                w: size,
                                h: size,
                            };
                            p.border(dc, square, fg, t.line)?;
                            if on {
                                p.fill(
                                    dc,
                                    square.inset(t.mark_inset as i32),
                                    if pressed || !n.enabled { fg } else { t.accent },
                                )?
                            }
                            let shift = size + t.gap as i32;
                            text.x += shift;
                            text.w -= shift;
                        } else {
                            flags |= DT_CENTER;
                        }
                    }
                    if !n.text.is_empty() && text.w > 0 && text.h > 0 {
                        if SetTextColor(dc, fg.raw()) == u32::MAX {
                            return Err(fail("text color"));
                        }
                        check(
                            DrawTextW(
                                dc,
                                n.text.as_ptr(),
                                n.text.len() as i32,
                                &mut text.raw(),
                                flags,
                            ),
                            "DrawTextW",
                        )?;
                    }
                }
                Ok(())
            })();
            result.and(check(RestoreDC(dc, saved), "RestoreDC"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damage_tracks_old_new_and_focus() {
        fn scene(x: i32, focus: bool) -> Scene {
            let id = Id::Key("test");
            let node = Node {
                id,
                rect: Rect {
                    x,
                    y: 10,
                    w: 30,
                    h: 30,
                },
                kind: Kind::Button,
                text: Vec::new(),
                enabled: true,
                centered: true,
                draw: None,
            };
            Scene {
                nodes: Rc::new(alloc::vec![node]),
                input: Input {
                    focus: focus.then_some(id),
                    ..Input::default()
                },
                offset: 5,
                viewport: Rect {
                    x: 0,
                    y: 0,
                    w: 100,
                    h: 100,
                },
            }
        }
        let old = scene(0, false);
        assert_eq!(old.damage(&old), None);
        assert_eq!(
            scene(0, true).damage(&old),
            Some(Rect {
                x: 0,
                y: 5,
                w: 30,
                h: 30
            })
        );
        assert_eq!(
            scene(80, false).damage(&old),
            Some(Rect {
                x: 0,
                y: 5,
                w: 100,
                h: 30
            })
        );
    }
}

/// Drawing context borrowed only for the current canvas paint. All geometry
/// is relative to the canvas. GDI handles stay inside the toolkit.
pub struct Painter<'a> {
    dc: HDC,
    bounds: Rect,
    clip: Rect,
    palette: &'a Palette,
    fonts: Vec<((Font, bool, bool), HGDIOBJ)>,
    brushes: Vec<(Color, HBRUSH)>,
}

impl<'a> Painter<'a> {
    fn new(dc: HDC, bounds: Rect, clip: Rect, palette: &'a Palette) -> Self {
        Self {
            dc,
            bounds,
            palette,
            clip: Rect {
                x: clip.x - bounds.x,
                y: clip.y - bounds.y,
                ..clip
            },
            fonts: Vec::new(),
            brushes: Vec::new(),
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.bounds.w, self.bounds.h)
    }
    pub fn damage(&self) -> Rect {
        self.clip
    }

    fn absolute(&self, r: Rect) -> Rect {
        Rect {
            x: self.bounds.x + r.x.clamp(-500_000, 500_000),
            y: self.bounds.y + r.y.clamp(-500_000, 500_000),
            w: r.w.clamp(0, 500_000),
            h: r.h.clamp(0, 500_000),
        }
    }

    /// Intersect a temporary clip and restore the paint DC after the closure.
    pub fn with_clip(&mut self, r: Rect, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let old = self.clip;
        let hit = old.intersect(Rect {
            x: r.x.clamp(-500_000, 500_000),
            y: r.y.clamp(-500_000, 500_000),
            w: r.w.clamp(0, 500_000),
            h: r.h.clamp(0, 500_000),
        });
        if hit.w == 0 || hit.h == 0 {
            return Ok(());
        }
        let r = self.absolute(hit);
        // SAFETY: this is the live BeginPaint DC. Each successful save is paired
        // with a restore before a caller can reuse the borrowed context.
        let saved = unsafe { SaveDC(self.dc) };
        if saved == 0 {
            return Err(fail("canvas SaveDC"));
        }
        self.clip = hit;
        let result = check(
            unsafe { IntersectClipRect(self.dc, r.x, r.y, r.x + r.w, r.y + r.h) },
            "canvas clip",
        )
        .and_then(|_| draw(self));
        self.clip = old;
        result.and(check(
            unsafe { RestoreDC(self.dc, saved) },
            "canvas RestoreDC",
        ))
    }

    pub fn fill(&mut self, r: Rect, color: Color) -> Result<()> {
        let r = self.absolute(r);
        if r.w == 0 || r.h == 0 {
            return Ok(());
        }
        let brush = if let Some((_, brush)) = self.brushes.iter().find(|(c, _)| *c == color) {
            *brush
        } else {
            // SAFETY: created brush is uniquely owned here and never selected.
            unsafe {
                if self.brushes.len() == 32 {
                    check(
                        DeleteObject(self.brushes.remove(0).1),
                        "delete canvas brush",
                    )?;
                }
                let brush = CreateSolidBrush(color.raw());
                if brush.is_null() {
                    return Err(fail("canvas brush"));
                }
                self.brushes.push((color, brush));
                brush
            }
        };
        // SAFETY: initialized RECT and live brush are borrowed by the paint DC.
        check(
            unsafe { FillRect(self.dc, &r.raw(), brush) },
            "canvas FillRect",
        )
    }

    pub fn text(
        &mut self,
        r: Rect,
        text: &str,
        color: Color,
        font: Font,
        bold: bool,
        underline: bool,
    ) -> Result<()> {
        if text.is_empty() || r.w <= 0 || r.h <= 0 {
            return Ok(());
        }
        if text.len() > 4096 {
            return Err(UiError::InvalidText);
        }
        let mut r = self.absolute(r).raw();
        let text: Vec<u16> = text.encode_utf16().collect();
        let font = self.font(font, bold, underline)?;
        // SAFETY: the previous selection remains live and is restored before
        // another canvas operation. DrawTextW reads the explicit UTF-16 length.
        unsafe {
            let previous = SelectObject(self.dc, font);
            if previous.is_null() {
                return Err(fail("canvas select font"));
            }
            let result = if SetTextColor(self.dc, color.raw()) == u32::MAX {
                Err(fail("canvas SetTextColor"))
            } else {
                check(
                    DrawTextW(
                        self.dc,
                        text.as_ptr(),
                        text.len() as i32,
                        &mut r,
                        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                    ),
                    "canvas DrawText",
                )
            };
            result.and(if SelectObject(self.dc, previous).is_null() {
                Err(fail("canvas restore font"))
            } else {
                Ok(())
            })
        }
    }

    fn font(&mut self, font: Font, bold: bool, underline: bool) -> Result<HGDIOBJ> {
        let key = (font, bold, underline);
        if let Some((_, f)) = self.fonts.iter().find(|(k, _)| *k == key) {
            return Ok(*f);
        }
        let Font::Face { name, height } = font else {
            return Ok(self.palette.font);
        };
        let mut desc = LOGFONTW {
            lfHeight: -i32::from(height.max(1)),
            lfWeight: if bold { 700 } else { 400 },
            lfUnderline: u8::from(underline),
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        for (i, u) in name.encode_utf16().enumerate() {
            if i >= 31 || u == 0 {
                return Err(UiError::InvalidText);
            }
            desc.lfFaceName[i] = u;
        }
        // SAFETY: all cached fonts are owned and are unselected between calls.
        unsafe {
            if self.fonts.len() == 32 {
                check(DeleteObject(self.fonts.remove(0).1), "delete canvas font")?;
            }
            let font = CreateFontIndirectW(&desc);
            if font.is_null() {
                return Ok(self.palette.font);
            }
            self.fonts.push((key, font));
            Ok(font)
        }
    }

    /// Paint and scale an initialized top-down BGRX bitmap. The bitmap stays
    /// borrowed only for the call. A 32-bit row needs no alignment padding.
    pub fn bitmap(&mut self, r: Rect, width: usize, height: usize, pixels: &[u8]) -> Result<()> {
        if width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || width * height * 4 != pixels.len()
        {
            return Err(UiError::InvalidView);
        }
        let r = self.absolute(r);
        if r.w == 0 || r.h == 0 {
            return Ok(());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: pixels.len() as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [[0; 4]; 1],
        };
        // SAFETY: 32-bit BI_RGB reads no color table, and the validated slice
        // contains every source row for the full synchronous blit.
        let n = unsafe {
            StretchDIBits(
                self.dc,
                r.x,
                r.y,
                r.w,
                r.h,
                0,
                0,
                width as i32,
                height as i32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        if n == -1 || n == 0 {
            Err(fail("canvas StretchDIBits"))
        } else {
            Ok(())
        }
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        // SAFETY: resources are never selected past a paint operation. Scoped
        // clip restoration also runs before the painter normally drops.
        for (_, object) in self.fonts.drain(..).chain(
            self.brushes
                .drain(..)
                .map(|(_, b)| ((Font::DefaultGui, false, false), b)),
        ) {
            unsafe {
                DeleteObject(object);
            }
        }
    }
}
