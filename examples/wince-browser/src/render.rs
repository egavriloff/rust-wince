use alloc::{format, string::String, vec::Vec};
use core::cell::{Cell, RefCell};
use wince_http::ticks;
use wince_ui::{Color, Font, Painter, Rect, UiError};
use wince_web::{
    css::{self, Family},
    form::Fields,
    html::Id,
    layout::{self, Page, Paint},
};

use crate::load::Loaded;

struct Snapshot {
    width: i32,
    page: Page,
}

pub struct Rendered {
    pub loaded: Loaded,
    pub fields: RefCell<Fields>,
    layout: RefCell<Option<Snapshot>>,
    scroll: Cell<i32>,
    height: Cell<i32>,
    pub timing: Cell<Option<(u32, u32)>>,
    fragment: RefCell<Option<String>>,
}

impl Rendered {
    pub fn new(loaded: Loaded) -> Self {
        let fields = Fields::from(&loaded.document);
        let fragment = match &loaded.location {
            crate::load::Location::Web(url) => url.fragment().map(String::from),
            _ => None,
        };
        Self {
            loaded,
            fields: RefCell::new(fields),
            layout: RefCell::new(None),
            scroll: Cell::new(0),
            height: Cell::new(0),
            timing: Cell::new(None),
            fragment: RefCell::new(fragment),
        }
    }

    pub fn reflow(&self) {
        self.layout.replace(None);
    }

    pub fn jump(&self, fragment: Option<&str>) {
        self.fragment.replace(fragment.map(String::from));
        if fragment.is_none() {
            self.scroll.set(0);
        }
    }

    pub fn scroll(&self, delta: i32) {
        self.scroll
            .set(self.scroll.get().saturating_add(delta).max(0));
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Id> {
        self.layout
            .borrow()
            .as_ref()?
            .page
            .hit(x, y + self.scroll.get())
    }

    pub fn draw(&self, p: &mut Painter<'_>) -> Result<(), UiError> {
        let (w, h) = p.size();
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let start = ticks();
        let mut layout = self.layout.borrow_mut();
        let rebuilt = layout.as_ref().is_none_or(|s| s.width != w);
        if rebuilt {
            let style = self.loaded.css.resolve(&self.loaded.document, w);
            let fields = self.fields.borrow();
            let page = Page::layout(
                &self.loaded.document,
                &style,
                w,
                |id| {
                    self.loaded
                        .images
                        .iter()
                        .find(|(i, _)| *i == id)
                        .map(|(_, b)| (b.width, b.height))
                },
                |id| fields.label(&self.loaded.document, id),
            );
            *layout = Some(Snapshot { width: w, page });
        }
        let layout_ms = ticks().wrapping_sub(start);
        let Some(snapshot) = layout.as_ref() else {
            return Ok(());
        };
        let page = &snapshot.page;
        let old_fragment = self.fragment.borrow_mut().take();
        if let Some(fragment) = old_fragment {
            let fragment = decode_fragment(&fragment);
            if let Some((_, y)) = page.anchors.iter().find(|(id, _)| {
                let n = &self.loaded.document.nodes[*id];
                n.attr("id") == Some(&fragment) || n.attr("name") == Some(&fragment)
            }) {
                self.scroll.set(*y);
            }
        }
        self.height.set(h);
        let offset = self.scroll.get().clamp(0, (page.height - h).max(0));
        self.scroll.set(offset);
        let viewport = Rect { x: 0, y: 0, w, h };
        let damage = p.damage();
        p.fill(damage, Color(255, 255, 255))?;
        for c in &page.commands {
            let r = translated(c.rect, offset);
            let clip = translated(c.clip, offset);
            if r.intersect(damage).intersect(clip).w == 0
                || r.intersect(damage).intersect(clip).h == 0
            {
                continue;
            }
            let draw = |p: &mut Painter<'_>| {
                match &c.paint {
                    Paint::Box {
                        background,
                        border,
                        thickness,
                    } => {
                        if let Some(bg) = background {
                            p.fill(r, color(*bg))?;
                        }
                        let t = (*thickness).min(r.w).min(r.h);
                        if t > 0 {
                            for edge in [
                                Rect { w: t, ..r },
                                Rect {
                                    x: r.x + r.w - t,
                                    w: t,
                                    ..r
                                },
                                Rect { h: t, ..r },
                                Rect {
                                    y: r.y + r.h - t,
                                    h: t,
                                    ..r
                                },
                            ] {
                                p.fill(edge, color(*border))?;
                            }
                        }
                    }
                    Paint::Text { text, style: s } => {
                        if let Some(bg) = s.background {
                            p.fill(r, color(bg))?;
                        }
                        let name = match s.family {
                            Family::Sans => "Tahoma",
                            Family::Serif => "Times New Roman",
                            Family::Mono => "Courier New",
                        };
                        p.text(
                            r,
                            text,
                            color(s.color),
                            Font::Face {
                                name,
                                height: s.font as u8,
                            },
                            s.bold,
                            s.underline,
                        )?;
                    }
                    Paint::Image { id, .. } => {
                        if let Some((_, img)) = self.loaded.images.iter().find(|(i, _)| i == id) {
                            if p.bitmap(r, img.width, img.height, &img.bgrx).is_err() {
                                p.fill(r, Color(218, 227, 233))?;
                                p.text(
                                    r,
                                    "Image unavailable",
                                    Color(55, 68, 77),
                                    Font::DefaultGui,
                                    false,
                                    false,
                                )?;
                            }
                        }
                    }
                }
                Ok(())
            };
            if clip.intersect(viewport) == viewport {
                draw(p)?;
            } else {
                p.with_clip(clip, draw)?;
            }
        }
        if page.height > h {
            let thumb = (h * h / page.height).clamp(8, h.max(8));
            let y = offset * (h - thumb) / (page.height - h);
            p.fill(
                Rect {
                    x: w - 3,
                    y,
                    w: 3,
                    h: thumb,
                },
                Color(112, 134, 157),
            )?;
        }
        if page.truncated && offset + h >= page.height {
            p.text(
                Rect {
                    x: 4,
                    y: (h - 26).max(0),
                    w: w - 8,
                    h: 24,
                },
                "Page layout limit reached",
                Color(140, 46, 16),
                Font::DefaultGui,
                true,
                false,
            )?;
        }
        if rebuilt || self.timing.get().is_none() {
            self.timing.set(Some((
                layout_ms,
                ticks().wrapping_sub(start).saturating_sub(layout_ms),
            )));
        }
        Ok(())
    }
}

fn color(c: css::Color) -> Color {
    Color(c.0, c.1, c.2)
}
fn translated(r: layout::Rect, y: i32) -> Rect {
    Rect {
        x: r.x,
        y: r.y - y,
        w: r.w,
        h: r.h,
    }
}
fn decode_fragment(raw: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = raw.as_bytes();
    while let Some((&b, rest)) = bytes.split_first() {
        if b == b'%' {
            if let Some(n) = rest
                .get(..2)
                .and_then(|b| core::str::from_utf8(b).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                out.push(n);
                bytes = &rest[2..];
                continue;
            }
        }
        out.push(b);
        bytes = rest;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn diagnostic(title: &str, body: &str) -> Rendered {
    let source = format!(
        "<title>{}</title><body><h2>{}</h2><pre>{}</pre></body>",
        crate::load::escape(title),
        crate::load::escape(title),
        crate::load::escape(body)
    );
    from_html(&source)
}

pub fn from_html(source: &str) -> Rendered {
    let document = wince_web::html::Document::parse(source).unwrap_or_else(|_| {
        wince_web::html::Document::parse("<body>Document exceeds display limits.</body>").unwrap()
    });
    Rendered::new(Loaded {
        location: crate::load::Location::Home,
        source: String::new(),
        document,
        css: css::Sheet::default(),
        images: Vec::new(),
        base: None,
        status: String::new(),
    })
}
