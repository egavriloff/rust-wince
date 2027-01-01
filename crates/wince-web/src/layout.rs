//! Compact document flow and display list. Coordinates are VGA client pixels.
//! Long pages allocate display commands instead of a page-sized bitmap.
use crate::{
    css::{Align, Color, Display, Family, Style},
    html::{Document, Id, Kind},
};
use alloc::{format, string::String, vec::Vec};

const MAX_HEIGHT: i32 = 240_000;
const MAX_COMMANDS: usize = 18000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn intersect(self, b: Self) -> Self {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        Self {
            x,
            y,
            w: (self.right().min(b.right()) - x).max(0),
            h: (self.bottom().min(b.bottom()) - y).max(0),
        }
    }
    fn right(self) -> i32 {
        self.x + self.w
    }
    fn bottom(self) -> i32 {
        self.y + self.h
    }
}

#[derive(Debug)]
pub enum Paint {
    Box {
        background: Option<Color>,
        border: Color,
        thickness: i32,
    },
    Text {
        text: String,
        style: Style,
    },
    Image {
        id: Id,
        background: Color,
    },
}

#[derive(Debug)]
pub struct Command {
    pub rect: Rect,
    pub clip: Rect,
    pub paint: Paint,
    pub target: Option<Id>,
}

#[derive(Debug)]
pub struct Page {
    pub height: i32,
    pub commands: Vec<Command>,
    pub anchors: Vec<(Id, i32)>,
    pub truncated: bool,
}

impl Page {
    pub fn hit(&self, x: i32, y: i32) -> Option<Id> {
        self.commands.iter().rev().find_map(|c| {
            (c.rect.contains(x, y) && c.clip.contains(x, y))
                .then_some(c.target)
                .flatten()
        })
    }

    pub fn layout(
        doc: &Document,
        styles: &[Style],
        width: i32,
        image: impl Fn(Id) -> Option<(usize, usize)>,
        value: impl Fn(Id) -> Option<String>,
    ) -> Self {
        let width = width.clamp(1, 2048);
        let clip = Rect {
            x: 0,
            y: 0,
            w: width,
            h: MAX_HEIGHT,
        };
        let mut engine = Engine {
            doc,
            styles,
            image,
            value,
            page: Page {
                height: 0,
                commands: Vec::new(),
                anchors: Vec::new(),
                truncated: false,
            },
        };
        engine.page.height = engine.block(0, 0, 0, width, clip, None, None);
        engine.page
    }
}

struct Engine<'a, I, V> {
    doc: &'a Document,
    styles: &'a [Style],
    image: I,
    value: V,
    page: Page,
}

struct Flow {
    x: i32,
    y: i32,
    w: i32,
    used: i32,
    h: i32,
    align: Align,
    clip: Rect,
    line: Vec<Command>,
    space: bool,
}

impl Flow {
    fn new(x: i32, y: i32, w: i32, align: Align, clip: Rect) -> Self {
        Self {
            x,
            y,
            w,
            used: 0,
            h: 0,
            align,
            clip,
            line: Vec::new(),
            space: false,
        }
    }

    fn flush(&mut self, commands: &mut Vec<Command>, min_height: i32) {
        let gap = (self.w - self.used).max(0);
        let shift = match self.align {
            Align::Left => 0,
            Align::Center => gap / 2,
            Align::Right => gap,
        };
        for mut cmd in self.line.drain(..) {
            if commands.len() == MAX_COMMANDS {
                break;
            }
            cmd.rect.x += shift;
            cmd.rect.y += (self.h - cmd.rect.h).max(0);
            commands.push(cmd);
        }
        self.y += self.h.max(min_height);
        self.used = 0;
        self.h = 0;
        self.space = false;
    }

    fn push(&mut self, paint: Paint, width: i32, height: i32, target: Option<Id>) {
        self.line.push(Command {
            rect: Rect {
                x: self.x + self.used,
                y: self.y,
                w: width,
                h: height,
            },
            clip: self.clip,
            paint,
            target,
        });
        self.used += width;
        self.h = self.h.max(height);
    }
}

fn glyph(c: char, s: Style) -> i32 {
    let factor = if s.family == Family::Mono {
        64
    } else if c >= '⺀' {
        105
    } else if c.is_whitespace() || "ilI!.,:;|\x27".contains(c) {
        33
    } else if "mMwW@%".contains(c) {
        89
    } else if c.is_uppercase() {
        71
    } else {
        58
    };
    ((s.font * (factor + if s.bold { 6 } else { 0 }) + 99) / 100).max(1)
}

impl<I: Fn(Id) -> Option<(usize, usize)>, V: Fn(Id) -> Option<String>> Engine<'_, I, V> {
    fn limited(&mut self, y: i32) -> bool {
        if y >= MAX_HEIGHT || self.page.commands.len() >= MAX_COMMANDS {
            self.page.truncated = true;
        }
        self.page.truncated
    }

    fn style(&self, id: Id) -> Style {
        self.styles.get(id).copied().unwrap_or_default()
    }

    fn anchor(&mut self, id: Id, y: i32) {
        let n = &self.doc.nodes[id];
        if n.attr("id").is_some() || (n.tag() == "a" && n.attr("name").is_some()) {
            self.page.anchors.push((id, y));
        }
    }

    fn block(
        &mut self,
        id: Id,
        x: i32,
        y: i32,
        w: i32,
        clip: Rect,
        background: Option<Color>,
        target: Option<Id>,
    ) -> i32 {
        if self.limited(y) {
            return y.min(MAX_HEIGHT);
        }
        let n = &self.doc.nodes[id];
        let target = if n.tag() == "a" && n.attr("href").is_some() {
            Some(id)
        } else {
            target
        };
        let s = self.style(id);
        if s.display == Display::None {
            return y;
        }
        let [mt, mr, mb, ml] = s.margin;
        let [pt, pr, pb, pl] = s.padding.map(|px| px.min(w / 4));
        let x = x + ml.min(w / 4);
        let max_width = (w - ml.min(w / 4) - mr.min(w / 4)).max(1);
        let w = s
            .width
            .resolve(max_width)
            .unwrap_or(max_width)
            .clamp(1, max_width);
        let y = y + mt;
        self.anchor(id, y);
        let start = y + pt + s.border;
        let inner = (w - pr - pl - 2 * s.border).max(1);
        let left = x + pl + s.border;
        let fill = s.background.or(background);
        let specified_height = s
            .height
            .resolve(clip.h)
            .filter(|_| matches!(s.height, crate::css::Length::Px(_)));
        let clip = if s.clip {
            clip.intersect(Rect {
                x,
                y,
                w,
                h: specified_height.unwrap_or(clip.h),
            })
        } else {
            clip
        };
        let placeholder = self.page.commands.len();
        let decorated = s.background.is_some()
            || s.border > 0
            || n.tag() == "hr"
            || matches!(s.display, Display::Cell);
        if decorated {
            self.page.commands.push(Command {
                rect: Rect { x, y, w, h: 0 },
                clip,
                paint: Paint::Box {
                    background: s.background,
                    border: s.border_color,
                    thickness: s
                        .border
                        .max(i32::from(n.tag() == "hr" || s.display == Display::Cell)),
                },
                target: None,
            });
        }
        let mut f = Flow::new(left, start, inner, s.align, clip);
        if n.tag() == "li" {
            let prefix = n
                .parent
                .filter(|&p| self.doc.nodes[p].tag() == "ol")
                .map_or("• ".into(), |p| {
                    let i = self.doc.nodes[p]
                        .children
                        .iter()
                        .copied()
                        .take_while(|&child| child != id)
                        .filter(|&child| self.doc.nodes[child].tag() == "li")
                        .count()
                        + 1;
                    format!("{i}. ")
                });
            self.text(&mut f, &prefix, s, None);
        }
        if n.tag() == "hr" {
            f.y += 1;
        }
        if (s.display == Display::Row || (s.display == Display::Flex && !s.flex_column))
            && !n.children.is_empty()
        {
            let children: Vec<_> = n
                .children
                .iter()
                .copied()
                .filter(|&child| {
                    !self.doc.nodes[child].tag().is_empty()
                        && self.style(child).display != Display::None
                })
                .take(16)
                .collect();
            let count = children.len() as i32;
            if count > 0 {
                let gap = s.gap.min(inner / count / 2);
                let column = ((inner - gap * (count - 1)) / count).max(1);
                for (i, child) in children.into_iter().enumerate() {
                    f.y = f.y.max(self.block(
                        child,
                        left + i as i32 * (column + gap),
                        start,
                        column,
                        clip,
                        fill,
                        target,
                    ));
                }
            }
        } else if matches!(n.kind, Kind::Text(_))
            || matches!(
                n.tag(),
                "img" | "input" | "textarea" | "select" | "button" | "br"
            )
        {
            self.inline(id, &mut f, target, fill);
        } else {
            for &child in &n.children {
                if self.limited(f.y) {
                    break;
                }
                self.child(child, &mut f, target, fill);
                if s.display == Display::Flex && s.flex_column {
                    f.y += s.gap;
                }
            }
        }
        f.flush(&mut self.page.commands, 0);
        let natural = (f.y + pb + s.border - y).max(0);
        let h = specified_height.map_or(
            natural,
            |height| if s.clip { height } else { natural.max(height) },
        );
        if decorated {
            self.page.commands[placeholder].rect.h = h;
        }
        (y + h + mb).min(MAX_HEIGHT)
    }

    fn child(&mut self, id: Id, f: &mut Flow, target: Option<Id>, bg: Option<Color>) {
        let s = self.style(id);
        match s.display {
            Display::None => {}
            Display::Inline => self.inline(id, f, target, bg),
            _ => {
                f.flush(&mut self.page.commands, 0);
                f.y = self.block(id, f.x, f.y, f.w, f.clip, bg, target);
            }
        }
    }

    fn inline(&mut self, id: Id, f: &mut Flow, target: Option<Id>, bg: Option<Color>) {
        if self.limited(f.y) {
            return;
        }
        self.anchor(id, f.y);
        let node = &self.doc.nodes[id];
        let style = self.style(id);
        let target = if node.tag() == "a" && node.attr("href").is_some() {
            Some(id)
        } else {
            target
        };
        match &node.kind {
            Kind::Text(text) => self.text(f, text, style, target),
            _ => match node.tag() {
                "br" => f.flush(&mut self.page.commands, style.font + 5),
                "img" => {
                    if let Some((w, h)) = (self.image)(id) {
                        let iw = node
                            .attr("width")
                            .and_then(|v| v.parse::<i32>().ok())
                            .filter(|&n| n > 0);
                        let ih = node
                            .attr("height")
                            .and_then(|v| v.parse::<i32>().ok())
                            .filter(|&n| n > 0);
                        let desired = style
                            .width
                            .resolve(f.w)
                            .or(iw)
                            .unwrap_or(w as i32)
                            .clamp(1, 2048);
                        let width = desired.min(f.w);
                        let height = style
                            .height
                            .resolve(f.w)
                            .or(ih)
                            .map_or(h as i32 * width / w.max(1) as i32, |v| {
                                v.clamp(1, 2048) * width / desired
                            })
                            .clamp(1, 2048);
                        if f.used + width > f.w {
                            f.flush(&mut self.page.commands, 0);
                        }
                        f.push(
                            Paint::Image {
                                id,
                                background: bg.unwrap_or(Color(255, 255, 255)),
                            },
                            width,
                            height,
                            target,
                        );
                    } else if let Some(alt) = node.attr("alt") {
                        self.text(f, alt, style, target);
                    }
                }
                "input" | "textarea" | "select" | "button" => {
                    if let Some(value) = (self.value)(id) {
                        let control = Style {
                            background: Some(Color(233, 238, 245)),
                            color: Color(22, 52, 80),
                            ..style
                        };
                        self.text(f, &format!("[{value}]"), control, Some(id));
                    }
                }
                _ => {
                    for &child in &node.children {
                        self.child(child, f, target, style.background.or(bg));
                    }
                }
            },
        }
    }

    fn text(&mut self, f: &mut Flow, text: &str, s: Style, target: Option<Id>) {
        let mut piece = String::new();
        let mut width = 0;
        let height = s.font + 6;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if self.limited(f.y) {
                return;
            }
            if s.pre && c == '\n' {
                self.piece(f, &mut piece, &mut width, s, target);
                f.flush(&mut self.page.commands, height);
                continue;
            }
            if !s.pre && c.is_ascii_whitespace() {
                f.space = true;
                continue;
            }
            // Keep each word together when it fits, including across ordinary spaces.
            let mut word_width = glyph(c, s);
            let mut word = String::new();
            word.push(c);
            if !s.pre {
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_whitespace() || word_width >= f.w {
                        break;
                    }
                    word_width += glyph(next, s);
                    word.push(next);
                    chars.next();
                }
            }
            let space = if f.space && f.used + width > 0 {
                glyph(' ', s)
            } else {
                0
            };
            if f.used + width + space + word_width > f.w && f.used + width > 0 {
                self.piece(f, &mut piece, &mut width, s, target);
                f.flush(&mut self.page.commands, 0);
            } else if space > 0 {
                piece.push(' ');
                width += space;
            }
            f.space = false;
            for c in word.chars() {
                let advance = glyph(c, s).min(f.w);
                if f.used + width + advance > f.w || piece.len() >= 900 {
                    self.piece(f, &mut piece, &mut width, s, target);
                    f.flush(&mut self.page.commands, 0);
                }
                piece.push(c);
                width += advance;
            }
        }
        self.piece(f, &mut piece, &mut width, s, target);
    }

    fn piece(
        &self,
        f: &mut Flow,
        piece: &mut String,
        width: &mut i32,
        s: Style,
        target: Option<Id>,
    ) {
        if piece.is_empty() {
            return;
        }
        f.push(
            Paint::Text {
                text: core::mem::take(piece),
                style: s,
            },
            core::mem::take(width),
            s.font + 6,
            target,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::Sheet;
    #[test]
    fn wraps_hits_and_keeps_boxes_in_viewport() {
        let doc = Document::parse("<p><a href='/next'>one two three four five</a><img src=x alt=x><i style='display:none'>hidden</i></p>").unwrap();
        let style = Sheet::default().resolve(&doc, 100);
        let page = Page::layout(&doc, &style, 100, |_| Some((600, 300)), |_| None);
        let link = doc.nodes.iter().position(|n| n.tag() == "a").unwrap();
        let first = page
            .commands
            .iter()
            .find(|c| c.target == Some(link))
            .unwrap();
        assert_eq!(page.hit(first.rect.x + 1, first.rect.y + 1), Some(link));
        assert!(page.height > 70);
        assert!(page.commands.iter().all(|c| c.rect.right() <= 100));
        assert!(
            !page
                .commands
                .iter()
                .any(|c| matches!(&c.paint, Paint::Text { text,.. } if text.contains("hidden")))
        );
    }
}
