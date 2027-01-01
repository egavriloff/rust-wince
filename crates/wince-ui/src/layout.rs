use super::*;
use alloc::rc::Rc;
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn inset(self, d: i32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2 * d).max(0),
            h: (self.h - 2 * d).max(0),
        }
    }
    pub fn union(self, b: Self) -> Self {
        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        Self {
            x,
            y,
            w: (self.x + self.w).max(b.x + b.w) - x,
            h: (self.y + self.h).max(b.y + b.h) - y,
        }
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(self, b: Self) -> Self {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        Self {
            x,
            y,
            w: ((self.x + self.w).min(b.x + b.w) - x).max(0),
            h: ((self.y + self.h).min(b.y + b.h) - y).max(0),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Id {
    Key(&'static str),
    Position(usize),
}
pub(super) struct Node {
    pub id: Id,
    pub rect: Rect,
    pub kind: Kind,
    pub text: Vec<u16>,
    pub enabled: bool,
    pub centered: bool,
    pub draw: Option<Draw>,
}
impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.rect == other.rect
            && self.kind == other.kind
            && self.text == other.text
            && self.enabled == other.enabled
            && self.centered == other.centered
            && match (&self.draw, &other.draw) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}
impl Node {
    pub fn colors(&self, t: Theme, pressed: bool) -> (Color, Color) {
        if self.kind == Kind::Label {
            (t.surface, t.text)
        } else if !self.enabled {
            (t.face, t.disabled)
        } else if pressed {
            (t.accent, t.on_accent)
        } else if self.kind == Kind::Button {
            (t.face, t.text)
        } else {
            (t.surface, t.text)
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Input {
    pub focus: Option<Id>,
    pub armed: Option<Id>,
    pub inside: bool,
    pub key: Option<usize>,
}
impl Input {
    pub fn cancel(&mut self) {
        self.armed = None;
        self.inside = false;
        self.key = None;
    }
    pub fn press(&mut self, id: Id, key: Option<usize>) {
        self.focus = Some(id);
        self.armed = Some(id);
        self.key = key;
        self.inside = true;
    }
    pub fn release(&mut self, hit: Option<Id>, key: Option<usize>) -> Option<Id> {
        if self.key != key {
            return None;
        }
        let result = self.armed.filter(|id| Some(*id) == hit);
        self.cancel();
        result
    }
}
pub(super) struct Frame<M> {
    pub nodes: Rc<Vec<Node>>,
    pub handlers: Vec<Handler<M>>,
}
impl<M> Frame<M> {
    pub fn build(
        mut view: Element<M>,
        width: i32,
        height: i32,
        t: Theme,
        mut measure: impl FnMut(&[u16]) -> Result<(i32, i32)>,
    ) -> Result<Self> {
        let mut count = 0;
        view.measure(t, &mut measure, 1, &mut count)?;
        if view.kind == Kind::Column && view.children.last().is_some_and(|c| c.kind == Kind::Canvas)
        {
            let extra = (height - view.size.1).max(0);
            let last = view.children.last_mut().ok_or(UiError::InvalidView)?;
            last.size.1 += extra;
            view.size.1 += extra;
        }
        let mut f = Self {
            nodes: Rc::new(Vec::with_capacity(count)),
            handlers: Vec::with_capacity(count),
        };
        let rect = Rect {
            x: 0,
            y: 0,
            w: width.clamp(0, 65535),
            h: view.size.1,
        };
        view.place(rect, t, &mut f)?;
        Ok(f)
    }
    pub fn index(&self, id: Id) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id && n.enabled)
    }
    pub fn next(&self, id: Option<Id>, back: bool) -> Option<Id> {
        let len = self.nodes.len();
        if len == 0 {
            return None;
        }
        let start = id
            .and_then(|i| self.index(i))
            .unwrap_or(if back { 0 } else { len - 1 });
        (1..=len)
            .map(|d| &self.nodes[(start + if back { len - d } else { d }) % len])
            .find(|n| n.enabled)
            .map(|n| n.id)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Id> {
        self.nodes
            .iter()
            .rev()
            .find(|n| n.enabled && n.rect.contains(x, y))
            .map(|n| n.id)
    }
    pub fn activate(&self, id: Id) -> Option<M>
    where
        M: Clone,
    {
        let i = self.index(id)?;
        match (&self.handlers[i], self.nodes[i].kind) {
            (Handler::Press(m), _) => Some(m.clone()),
            (Handler::Toggle(make), Kind::Check(on)) => Some(make(!on)),
            _ => None,
        }
    }
}
impl<M> Element<M> {
    fn measure(
        &mut self,
        t: Theme,
        f: &mut impl FnMut(&[u16]) -> Result<(i32, i32)>,
        depth: u8,
        count: &mut usize,
    ) -> Result<()> {
        *count += 1;
        if depth > 32 || *count > 256 || self.text.len() > 4096 || self.text.contains(&0) {
            return Err(UiError::InvalidView);
        }
        let (mut w, mut h) = (0, 0);
        let gap = self.gap.unwrap_or(t.gap) as i32;
        let inset = t.inset as i32;
        match self.kind {
            Kind::Column | Kind::Container | Kind::Row => {
                for (i, c) in self.children.iter_mut().enumerate() {
                    c.measure(t, f, depth + 1, count)?;
                    let space = if i == 0 { 0 } else { gap };
                    if self.kind == Kind::Row {
                        w += space + c.size.0;
                        h = h.max(c.size.1)
                    } else {
                        h += space + c.size.1;
                        w = w.max(c.size.0)
                    }
                }
            }
            Kind::Canvas => {}
            k => {
                if matches!(k, Kind::Edit | Kind::Password)
                    && (self.key.is_none()
                        || !self.enabled
                        || self.text.len() > 128
                        || self.text.iter().any(|u| matches!(u, 10 | 13)))
                {
                    return Err(UiError::InvalidText);
                }
                (w, h) = f(&self.text)?;
                if !(0..=1_000_000).contains(&w) || !(0..=65535).contains(&h) {
                    return Err(UiError::InvalidView);
                }
                if k != Kind::Label {
                    w = (w + 2 * inset).max(t.target as i32);
                    let minimum_height = match k {
                        Kind::Edit | Kind::Password => t.editor_height,
                        Kind::Check(_) => t.checkbox_height,
                        _ => t.target,
                    };
                    h = (h + 2 * inset).max(minimum_height as i32);
                    if matches!(k, Kind::Check(_)) {
                        w += t.check_size as i32 + gap;
                        h = h.max(t.check_size as i32 + 2 * inset)
                    }
                }
            }
        }
        let pad = 2 * self.padding as i32;
        self.size = (
            match self.width {
                Length::Px(px) => px as i32,
                _ => w + pad,
            },
            h + pad,
        );
        Ok(())
    }
    fn place(self, bounds: Rect, t: Theme, out: &mut Frame<M>) -> Result<()> {
        let r = bounds.inset(self.padding as i32);
        if !matches!(self.kind, Kind::Row | Kind::Container | Kind::Column) {
            let id = self
                .key
                .map(Id::Key)
                .unwrap_or(Id::Position(out.nodes.len()));
            if out.nodes.iter().any(|n| {
                n.id == id
                    || (matches!(n.kind, Kind::Edit | Kind::Password)
                        && matches!(self.kind, Kind::Edit | Kind::Password))
            }) {
                return Err(UiError::InvalidView);
            }
            Rc::get_mut(&mut out.nodes)
                .ok_or(UiError::InvalidView)?
                .push(Node {
                    id,
                    rect: r,
                    kind: self.kind,
                    text: self.text,
                    enabled: self.enabled && self.kind != Kind::Label,
                    centered: self.centered,
                    draw: self.draw,
                });
            out.handlers.push(self.handler);
            return Ok(());
        }
        let row = self.kind == Kind::Row;
        let gap = self.gap.unwrap_or(t.gap) as i32;
        let mut left = r.w - gap * (self.children.len() as i32 - 1).max(0);
        let mut fills = 0;
        for c in &self.children {
            if matches!(c.width, Length::Fill) {
                fills += 1
            } else {
                left -= c.size.0
            }
        }
        left = left.max(0);
        let mut pos = 0;
        for c in self.children {
            let w = if !matches!(c.width, Length::Fill) {
                c.size.0
            } else if !row {
                r.w
            } else {
                let share = (left + fills - 1) / fills;
                left -= share;
                fills -= 1;
                share
            };
            let h = c.size.1;
            let (x, y) = if row {
                (r.x + pos, r.y + (r.h - h) / 2)
            } else {
                (r.x, r.y + pos)
            };
            c.place(Rect { x, y, w, h }.intersect(r), t, out)?;
            pos += if row { w } else { h };
            pos += gap;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn build<M>(e: Element<M>, width: i32, t: Theme) -> Result<Frame<M>> {
        Frame::build(e, width, 0, t, |s| Ok((s.len() as i32 * 10, 20)))
    }
    #[test]
    fn canvas_fills_the_remaining_client_height() {
        let view = column([button("Go", ()), canvas(|_| Ok(()), |_| ())]);
        let frame = Frame::build(view, 480, 640, Theme::default(), |_| Ok((18, 24))).unwrap();
        assert_eq!(frame.nodes[1].rect.y + frame.nodes[1].rect.h, 640);
        assert!(frame.nodes[1].draw.is_some());
    }

    #[test]
    fn odd_fill_and_insets() {
        let view = container(
            row([
                label::<()>("a").width(Length::Px(32)),
                label("b").width(Length::Fill),
                label("c").width(Length::Fill),
            ])
            .spacing(4),
        )
        .padding(5);
        let f = build(view, 111, Theme::default()).unwrap();
        assert_eq!(
            f.nodes[1].rect,
            Rect {
                x: 41,
                y: 5,
                w: 31,
                h: 20
            }
        );
        assert_eq!(
            f.nodes[2].rect,
            Rect {
                x: 76,
                y: 5,
                w: 30,
                h: 20
            }
        );
    }
    #[test]
    fn tiny_clients_clip_and_edges_do_not_overlap() {
        let view = || row([button("x", 1).width(Length::Px(10)), button("y", 2)]).spacing(0);
        let f = build(view(), 11, Theme::default()).unwrap();
        assert_eq!(f.hit(9, 0), Some(Id::Position(0)));
        assert_eq!(f.hit(10, 0), Some(Id::Position(1)));
        assert_eq!(f.hit(11, 0), None);
        assert_eq!(f.hit(-1, 0), None);
        assert_eq!(build(view(), 0, Theme::default()).unwrap().hit(0, 0), None);
    }
    #[test]
    fn theme_controls_geometry_and_states() {
        let t = Theme {
            gap: 3,
            target: 61,
            accent: Color(1, 2, 3),
            ..Theme::default()
        };
        let f = build(
            column([button("go", ()), button("stop", ()).enabled(false)]),
            100,
            t,
        )
        .unwrap();
        assert_eq!(f.nodes[1].rect.y, 64);
        assert_eq!(f.nodes[0].colors(t, false), (t.face, t.text));
        assert_eq!(f.nodes[0].colors(t, true), (t.accent, t.on_accent));
        assert_eq!(f.nodes[1].colors(t, true), (t.face, t.disabled));
        assert_eq!(f.hit(0, 64), None);
        assert_eq!(f.activate(Id::Position(1)), None);
    }
    #[test]
    fn key_order_and_checkbox() {
        let f = build(
            column([
                label("title"),
                button("skip", true).enabled(false),
                checkbox("on", true, |v| v).key("check"),
                button("ok", true).key("ok"),
            ]),
            480,
            Theme::default(),
        )
        .unwrap();
        let id = Id::Key("check");
        assert_eq!(f.next(None, false), Some(id));
        assert_eq!(f.next(Some(id), true), Some(Id::Key("ok")));
        assert_eq!(f.next(Some(Id::Key("ok")), false), Some(id));
        assert_eq!(f.activate(id), Some(false));
        let other = build(
            column([
                button("ok", true).key("ok"),
                checkbox("on", false, |v| v).key("check"),
            ]),
            480,
            Theme::default(),
        )
        .unwrap();
        assert_eq!(other.index(id), Some(1));
        assert_eq!(other.activate(id), Some(true));
    }
    #[test]
    fn presses_cancel_and_release_once() {
        let mut i = Input::default();
        let id = Id::Key("a");
        i.press(id, None);
        assert_eq!(i.release(Some(Id::Key("b")), None), None);
        i.press(id, None);
        i.cancel();
        assert_eq!(i.release(Some(id), None), None);
        i.press(id, Some(13));
        assert_eq!(i.release(Some(id), Some(32)), None);
        assert_eq!(i.release(Some(id), Some(13)), Some(id));
        assert_eq!(i.release(Some(id), Some(13)), None);
    }
    #[test]
    fn invalid_trees_and_metrics() {
        let mut view = label::<()>("x");
        for _ in 0..32 {
            view = container(view)
        }
        assert!(matches!(
            build(view, 100, Theme::default()),
            Err(UiError::InvalidView)
        ));
        assert!(
            build(
                row([button("a", ()).key("a"), button("b", ()).key("a")]),
                100,
                Theme::default()
            )
            .is_err()
        );
        assert!(
            Frame::build(label::<()>("x"), 100, 0, Theme::default(), |_| Err(
                UiError::Busy
            ))
            .is_err()
        );
    }
    #[test]
    fn vga_theme_sizes_controls_from_device_pixels() {
        let theme = Theme::default();
        let frame = Frame::build(
            column([
                button("Add", ()),
                text_input("", |_| ()).key("edit"),
                checkbox("Step", false, |_| ()),
            ]),
            480,
            0,
            theme,
            |_| Ok((42, 24)),
        )
        .unwrap();
        assert_eq!(frame.nodes[0].rect.h, 56);
        assert_eq!(frame.nodes[1].rect.h, 52);
        assert_eq!(frame.nodes[2].rect.h, 44);
        assert_eq!(frame.nodes[1].rect.y, 56 + 6);
        assert_eq!(theme.focus_line, 2);
    }

    #[test]
    fn viewport_intersects_shell_and_sip_without_stacking_clearance() {
        let client = Rect {
            x: 0,
            y: 0,
            w: 480,
            h: 600,
        };
        let work = Rect {
            x: 8,
            y: 12,
            w: 464,
            h: 548,
        };
        assert_eq!(usable_client(client, Some(work), None, None, 36), work);
        let panel = Rect {
            x: 40,
            y: 350,
            w: 400,
            h: 180,
        };
        let desktop = Rect { h: 390, ..client };
        assert_eq!(
            usable_client(client, Some(work), Some(desktop), Some(panel), 36),
            Rect { h: 338, ..work }
        );
        let offscreen_panel = Rect { x: 480, ..panel };
        assert_eq!(
            usable_client(client, None, None, Some(offscreen_panel), 36),
            Rect { h: 564, ..client }
        );
        assert_eq!(usable_client(client, None, None, Some(client), 36).h, 0);
    }

    #[test]
    fn edit_bound_is_utf16() {
        let field = |s: &str| text_input(s, |s| s).key("edit");
        assert!(build(field(&"🦀".repeat(64)), 480, Theme::default()).is_ok());
        for s in [&"🦀".repeat(65)[..], "a\0b", "a\nb"] {
            assert!(build(field(s), 480, Theme::default()).is_err())
        }
        assert!(
            build(
                column([field(""), field("").key("second")]),
                480,
                Theme::default()
            )
            .is_err()
        );
    }
}

pub(super) fn usable_client(
    client: Rect,
    work: Option<Rect>,
    desktop: Option<Rect>,
    panel: Option<Rect>,
    bottom_clearance: u8,
) -> Rect {
    let mut usable = Rect {
        h: (client.h - i32::from(bottom_clearance)).max(0),
        ..client
    };
    for area in [work, desktop].into_iter().flatten() {
        usable = usable.intersect(area);
    }
    if let Some(panel) = panel {
        let overlap = usable.intersect(panel);
        if overlap.w > 0 && overlap.h > 0 {
            // Reserve the area above an intersecting SIP, including a floating panel.
            usable.h = overlap.y - usable.y;
        }
    }
    usable
}
