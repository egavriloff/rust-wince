//! Static cascade for simple selectors, descendant/child selectors and
//! width media queries. Properties outside the supported subset are ignored.
use crate::html::{Document, Id};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Inline,
    Block,
    None,
    Table,
    Row,
    Cell,
    Flex,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    Sans,
    Serif,
    Mono,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Length {
    #[default]
    Auto,
    Px(i32),
    Percent(i32),
}
impl Length {
    pub fn resolve(self, available: i32) -> Option<i32> {
        match self {
            Self::Auto => None,
            Self::Px(px) => Some(px),
            Self::Percent(p) => Some(available * p / 100),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: Color,
    pub background: Option<Color>,
    pub border_color: Color,
    pub border: i32,
    pub margin: [i32; 4],
    pub padding: [i32; 4],
    pub width: Length,
    pub height: Length,
    pub display: Display,
    pub align: Align,
    pub family: Family,
    pub font: i32,
    pub bold: bool,
    pub pre: bool,
    pub underline: bool,
    pub clip: bool,
    pub flex_column: bool,
    pub gap: i32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: Color(27, 30, 34),
            background: None,
            border_color: Color(130, 130, 130),
            border: 0,
            margin: [0; 4],
            padding: [0; 4],
            width: Length::Auto,
            height: Length::Auto,
            display: Display::Inline,
            align: Align::Left,
            family: Family::Sans,
            font: 18,
            bold: false,
            pre: false,
            underline: false,
            clip: false,
            flex_column: false,
            gap: 0,
        }
    }
}

fn defaults(doc: &Document, id: Id, parent: Style) -> Style {
    let n = &doc.nodes[id];
    let mut s = Style {
        color: parent.color,
        align: parent.align,
        family: parent.family,
        font: parent.font,
        bold: parent.bold,
        pre: parent.pre,
        underline: parent.underline,
        ..Style::default()
    };
    match n.tag() {
        "script" | "style" | "template" | "head" | "title" | "link" | "meta" | "base"
        | "iframe" | "object" | "embed" => s.display = Display::None,
        "html" | "#document" | "body" | "article" | "aside" | "div" | "footer" | "form"
        | "header" | "main" | "nav" | "section" | "figure" | "figcaption" | "fieldset"
        | "details" | "summary" | "ul" | "ol" | "li" | "dl" | "dt" | "dd" | "blockquote" | "p"
        | "pre" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "thead" | "tbody" | "tfoot" => {
            s.display = Display::Block
        }
        "table" => s.display = Display::Table,
        "tr" => s.display = Display::Row,
        "td" | "th" => {
            s.display = Display::Cell;
            s.padding = [3; 4];
        }
        _ => {}
    }
    match n.tag() {
        "body" => s.padding = [8; 4],
        "p" | "pre" | "blockquote" | "figure" | "table" | "hr" => s.margin = [6, 0, 8, 0],
        "ul" | "ol" | "dd" => s.padding[3] = 18,
        "a" if n.attr("href").is_some() => {
            s.color = Color(16, 68, 153);
            s.underline = true;
        }
        "b" | "strong" | "th" | "dt" => s.bold = true,
        "small" => s.font = (s.font * 4 / 5).max(10),
        "code" | "kbd" | "samp" => s.family = Family::Mono,
        _ => {}
    }
    if n.tag() == "pre" {
        s.pre = true;
        s.family = Family::Mono;
    }
    if n.tag().len() == 2 && matches!(n.tag().as_bytes(), [b'h', b'1'..=b'6']) {
        s.font = (s.font + (7 - (n.tag().as_bytes()[1] - b'0') as i32) * 2).min(48);
        s.bold = true;
        s.margin = [8, 0, 6, 0];
    }
    s
}

#[derive(Default)]
pub struct Sheet(Vec<Rule>);

#[derive(Clone, Copy, Default)]
struct Media {
    min: i32,
    max: Option<i32>,
}

struct Rule {
    selector: Selector,
    values: Vec<Declaration>,
    media: Media,
}

type Specificity = (u16, u16, u16);
struct Selector {
    parts: Vec<(Simple, bool)>,
    specificity: Specificity,
}

#[derive(Default)]
struct Simple {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

impl Selector {
    fn parse(mut text: &str) -> Option<Self> {
        text = text.trim();
        let mut parts = Vec::new();
        let mut specificity = (0, 0, 0);
        let mut direct = false;
        while !text.is_empty() {
            if parts.len() == 8 {
                return None;
            }
            let end = text
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(text.len());
            let mut segment = &text[..end];
            if segment.is_empty() {
                return None;
            }
            let mut s = Simple::default();
            if let Some(after) = segment.strip_prefix('*') {
                segment = after;
            } else {
                let n = segment.bytes().take_while(|&b| ident(b)).count();
                if n != 0 {
                    s.tag = Some(segment[..n].to_ascii_lowercase());
                    specificity.2 += 1;
                    segment = &segment[n..];
                }
            }
            while !segment.is_empty() {
                let marker = segment.as_bytes()[0];
                if !matches!(marker, b'#' | b'.') {
                    return None;
                }
                let n = segment[1..].bytes().take_while(|&b| ident(b)).count();
                if n == 0 || s.classes.len() == 12 {
                    return None;
                }
                let name = &segment[1..n + 1];
                if marker == b'#' {
                    if s.id.replace(name.into()).is_some() {
                        return None;
                    }
                    specificity.0 += 1;
                } else {
                    s.classes.push(name.into());
                    specificity.1 += 1;
                }
                segment = &segment[n + 1..];
            }
            parts.push((s, direct));
            text = text[end..].trim_start();
            direct = text.starts_with('>');
            if direct {
                text = text[1..].trim_start();
                if text.is_empty() {
                    return None;
                }
            }
        }
        (!parts.is_empty()).then_some(Self { parts, specificity })
    }

    fn matches(&self, doc: &Document, node: Id) -> bool {
        let mut id = node;
        let mut direct = true;
        for (part, to_parent) in self.parts.iter().rev() {
            loop {
                let n = &doc.nodes[id];
                let ok = !n.tag().is_empty()
                    && part.tag.as_deref().is_none_or(|tag| n.tag() == tag)
                    && part.id.as_deref().is_none_or(|id| n.attr("id") == Some(id))
                    && part.classes.iter().all(|class| {
                        n.attr("class")
                            .is_some_and(|v| v.split_ascii_whitespace().any(|c| c == class))
                    });
                if ok {
                    break;
                }
                if direct {
                    return false;
                }
                let Some(parent) = n.parent else {
                    return false;
                };
                id = parent;
            }
            direct = *to_parent;
            id = doc.nodes[id].parent.unwrap_or(0);
        }
        true
    }
}

#[repr(usize)]
#[derive(Clone, Copy)]
enum Property {
    Color,
    Background,
    BorderColor,
    Border,
    Mt,
    Mr,
    Mb,
    Ml,
    Pt,
    Pr,
    Pb,
    Pl,
    Width,
    Height,
    Display,
    Align,
    Family,
    Font,
    Bold,
    Pre,
    Underline,
    Clip,
    Direction,
    Gap,
}
const PROPERTY_COUNT: usize = Property::Gap as usize + 1;
#[derive(Clone)]
struct Declaration {
    property: Property,
    value: String,
    important: bool,
}

fn property(name: &str) -> Option<Property> {
    use Property::*;
    Some(match name {
        "color" => Color,
        "background" | "background-color" => Background,
        "border-color" => BorderColor,
        "border-width" => Border,
        "margin-top" => Mt,
        "margin-right" => Mr,
        "margin-bottom" => Mb,
        "margin-left" => Ml,
        "padding-top" => Pt,
        "padding-right" => Pr,
        "padding-bottom" => Pb,
        "padding-left" => Pl,
        "width" => Width,
        "height" => Height,
        "display" => Display,
        "text-align" => Align,
        "font-family" => Family,
        "font-size" => Font,
        "font-weight" => Bold,
        "white-space" => Pre,
        "text-decoration" => Underline,
        "overflow" => Clip,
        "flex-direction" => Direction,
        "gap" => Gap,
        _ => return None,
    })
}

fn declarations(text: &str) -> Vec<Declaration> {
    use Property::*;
    let mut out = Vec::new();
    for declaration in text.split(';').take(64) {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let (value, important) = value
            .rsplit_once('!')
            .filter(|(_, s)| s.trim().eq_ignore_ascii_case("important"))
            .map_or((value.trim(), false), |(s, _)| (s.trim(), true));
        if value.len() > 128 {
            continue;
        }
        let mut add = |property, value: &str| {
            out.push(Declaration {
                property,
                value: value.to_ascii_lowercase(),
                important,
            })
        };
        match name.as_str() {
            "margin" | "padding" => {
                let parts: Vec<_> = value.split_ascii_whitespace().take(5).collect();
                let edges = match parts.as_slice() {
                    [a] => [a, a, a, a],
                    [a, b] => [a, b, a, b],
                    [a, b, c] => [a, b, c, b],
                    [a, b, c, d] => [a, b, c, d],
                    _ => continue,
                };
                let properties = if name == "margin" {
                    [Mt, Mr, Mb, Ml]
                } else {
                    [Pt, Pr, Pb, Pl]
                };
                for (p, v) in properties.into_iter().zip(edges) {
                    add(p, v);
                }
            }
            "border" => {
                for part in value.split_ascii_whitespace() {
                    if part == "none" {
                        add(Border, "0");
                    }
                    if px(part).is_some() {
                        add(Border, part);
                    }
                    if color(part).is_some() {
                        add(BorderColor, part);
                    }
                }
            }
            _ => {
                if let Some(p) = property(&name) {
                    add(p, value);
                }
            }
        }
    }
    out
}

fn px(v: &str) -> Option<i32> {
    if v == "0" {
        return Some(0);
    }
    let v = v.strip_suffix("px")?.parse::<f32>().ok()?;
    v.is_finite().then(|| (v as i32).clamp(0, 4096))
}

fn length(v: &str) -> Option<Length> {
    if v == "auto" {
        return Some(Length::Auto);
    }
    if let Some(p) = v.strip_suffix('%').and_then(|n| n.parse::<i32>().ok()) {
        return Some(Length::Percent(p.clamp(0, 100)));
    }
    px(v).map(Length::Px)
}

fn color(v: &str) -> Option<Color> {
    let rgb = match v {
        "black" => 0,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "navy" => 0x000080,
        "yellow" => 0xffff00,
        "purple" => 0x800080,
        "orange" => 0xffa500,
        "teal" => 0x008080,
        _ => {
            if let Some(raw) = v.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
                let mut values = raw.split(',');
                let r = values.next()?.trim().parse::<u8>().ok()?;
                let g = values.next()?.trim().parse::<u8>().ok()?;
                let b = values.next()?.trim().parse::<u8>().ok()?;
                return values.next().is_none().then_some(Color(r, g, b));
            }
            let hex = v.strip_prefix('#')?;
            let n = u32::from_str_radix(hex, 16).ok()?;
            return match hex.len() {
                3 => Some(Color(
                    ((n >> 8) & 15) as u8 * 17,
                    ((n >> 4) & 15) as u8 * 17,
                    (n & 15) as u8 * 17,
                )),
                6 => Some(Color((n >> 16) as u8, (n >> 8) as u8, n as u8)),
                _ => None,
            };
        }
    };
    Some(Color((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

fn apply(s: &mut Style, parent: Style, d: &Declaration) -> Option<()> {
    use Property::*;
    let v = d.value.as_str();
    match d.property {
        Color => s.color = color(v)?,
        Background => {
            s.background = if v == "transparent" {
                None
            } else {
                Some(color(v)?)
            }
        }
        BorderColor => s.border_color = color(v)?,
        Border => s.border = px(v)?.min(16),
        Mt | Mr | Mb | Ml => s.margin[d.property as usize - Mt as usize] = px(v)?.min(96),
        Pt | Pr | Pb | Pl => s.padding[d.property as usize - Pt as usize] = px(v)?.min(96),
        Width => s.width = length(v)?,
        Height => s.height = length(v)?,
        Display => {
            s.display = match v {
                "none" => self::Display::None,
                "block" | "list-item" => self::Display::Block,
                "inline" => self::Display::Inline,
                "table" => self::Display::Table,
                "table-row" => self::Display::Row,
                "table-cell" => self::Display::Cell,
                "flex" => self::Display::Flex,
                _ => return None,
            }
        }
        Align => {
            s.align = match v {
                "center" => self::Align::Center,
                "right" | "end" => self::Align::Right,
                "left" | "start" | "justify" => self::Align::Left,
                _ => return None,
            }
        }
        Family => {
            s.family = if v.contains("mono") || v.contains("courier") {
                self::Family::Mono
            } else if v.contains("sans") || v.contains("tahoma") || v.contains("arial") {
                self::Family::Sans
            } else if v.contains("serif") || v.contains("times") {
                self::Family::Serif
            } else {
                return None;
            }
        }
        Font => {
            let f = length(v).and_then(|n| n.resolve(parent.font)).or_else(|| {
                let em = v.strip_suffix("em")?.parse::<f32>().ok()?;
                em.is_finite().then(|| (em * parent.font as f32) as i32)
            })?;
            s.font = f.clamp(10, 48);
        }
        Bold => {
            s.bold = match v {
                "bold" | "bolder" => true,
                "normal" | "lighter" => false,
                _ => v.parse::<u16>().ok()? >= 600,
            }
        }
        Pre => {
            s.pre = match v {
                "pre" | "pre-wrap" => true,
                "normal" => false,
                _ => return None,
            }
        }
        Underline => {
            s.underline = match v {
                "underline" => true,
                "none" => false,
                _ => return None,
            }
        }
        Clip => {
            s.clip = match v {
                "hidden" | "clip" => true,
                "visible" | "auto" | "scroll" => false,
                _ => return None,
            }
        }
        Direction => {
            s.flex_column = match v {
                "column" => true,
                "row" => false,
                _ => return None,
            }
        }
        Gap => s.gap = px(v)?.min(48),
    }
    Some(())
}

fn closing_brace(text: &str, first: usize) -> Option<usize> {
    let mut depth = 1u32;
    let mut quote = None;
    let mut escape = false;
    for (i, c) in text[first + 1..].char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if c == '\\' {
            escape = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                '\'' | '"' => quote = Some(c),
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(first + 1 + i);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn media(text: &str, mut m: Media) -> Option<Media> {
    let text = text.trim();
    let (kind, tests) = text
        .split_once('(')
        .map_or((text, ""), |(kind, t)| (kind, t));
    if !matches!(
        kind.trim().trim_end_matches("and").trim(),
        "" | "screen" | "all"
    ) {
        return None;
    }
    if tests.is_empty() {
        return Some(m);
    }
    for condition in tests.trim().split("and") {
        let (name, value) = condition
            .trim()
            .trim_start_matches('(')
            .strip_suffix(')')?
            .split_once(':')?;
        let n = px(value.trim())?;
        match name.trim() {
            "max-width" => m.max = Some(m.max.map_or(n, |old| old.min(n))),
            "min-width" => m.min = m.min.max(n),
            _ => return None,
        }
    }
    Some(m)
}

impl Sheet {
    pub fn append(&mut self, text: &str) {
        if text.len() > 96 * 1024 {
            return;
        }
        let mut cleaned = String::new();
        let mut rest = text;
        let mut quote = None;
        let mut escape = false;
        while let Some(c) = rest.chars().next() {
            if !escape && quote.is_none() && rest.starts_with("/*") {
                rest = rest[2..].find("*/").map_or("", |n| &rest[n + 4..]);
                cleaned.push(' ');
                continue;
            }
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if quote == Some(c) {
                quote = None;
            } else if quote.is_none() && matches!(c, '\'' | '"') {
                quote = Some(c);
            }
            cleaned.push(c);
            rest = &rest[c.len_utf8()..];
        }
        self.rules(&cleaned, Media::default(), 0);
    }

    fn rules(&mut self, mut rest: &str, condition: Media, depth: u8) {
        if depth > 3 {
            return;
        }
        while self.0.len() < 256 {
            let Some(first) = rest.find('{') else {
                break;
            };
            let prelude = rest[..first].trim().rsplit(';').next().unwrap_or("").trim();
            let Some(end) = closing_brace(rest, first) else {
                break;
            };
            let body = &rest[first + 1..end];
            rest = &rest[end + 1..];
            if let Some(test) = prelude.strip_prefix("@media") {
                if let Some(condition) = media(test, condition) {
                    self.rules(body, condition, depth + 1);
                }
            } else if !prelude.starts_with('@') {
                let values = declarations(body);
                if values.is_empty() {
                    continue;
                }
                for selector in prelude.split(',').take(16) {
                    if let Some(selector) = Selector::parse(selector) {
                        if self.0.len() == 256 {
                            break;
                        }
                        self.0.push(Rule {
                            selector,
                            values: values.clone(),
                            media: condition,
                        });
                    }
                }
            }
        }
    }

    pub fn resolve(&self, doc: &Document, viewport: i32) -> Vec<Style> {
        let mut styles = Vec::with_capacity(doc.nodes.len());
        for (id, node) in doc.nodes.iter().enumerate() {
            let parent = node.parent.map_or_else(Style::default, |id| styles[id]);
            if node.tag().is_empty() {
                styles.push(Style {
                    display: Display::Inline,
                    ..parent
                });
                continue;
            }
            let mut style = defaults(doc, id, parent);
            let mut wins = [None; PROPERTY_COUNT];
            let mut candidate = |d: &Declaration, inline, specificity, order| {
                let rank = (d.important, inline, specificity, order);
                let slot = &mut wins[d.property as usize];
                if slot.is_none_or(|old| rank >= old) && apply(&mut style, parent, d).is_some() {
                    *slot = Some(rank);
                }
            };
            for (order, rule) in self.0.iter().enumerate() {
                if viewport >= rule.media.min
                    && rule.media.max.is_none_or(|max| viewport <= max)
                    && rule.selector.matches(doc, id)
                {
                    for d in &rule.values {
                        candidate(d, false, rule.selector.specificity, order);
                    }
                }
            }
            if let Some(raw) = node.attr("style") {
                for d in declarations(raw) {
                    candidate(&d, true, (0, 0, 0), 0);
                }
            }
            if node.attr("hidden").is_some()
                || matches!(
                    node.tag(),
                    "script"
                        | "head"
                        | "title"
                        | "template"
                        | "style"
                        | "iframe"
                        | "object"
                        | "embed"
                        | "meta"
                        | "link"
                        | "base"
                )
            {
                style.display = Display::None;
            }
            styles.push(style);
        }
        styles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cascade_inheritance_and_media() {
        let doc = Document::parse(
            "<main id=m><p class=a style='color: blue'>hello<span>world</span></p></main>",
        )
        .unwrap();
        let mut sheet = Sheet::default();
        sheet.append("p {color:green;margin: 1px 5px} #m > .a { color: red !important; color: black } @media screen and (max-width: 480px) { p { display:none } }");
        let p = doc.nodes.iter().position(|n| n.tag() == "p").unwrap();
        let span = doc.nodes.iter().position(|n| n.tag() == "span").unwrap();
        let styles = sheet.resolve(&doc, 480);
        assert_eq!(styles[p].display, Display::None);
        assert_eq!(styles[p].margin, [1, 5, 1, 5]);
        assert_eq!(styles[span].color, Color(255, 0, 0));
        assert_eq!(sheet.resolve(&doc, 481)[p].display, Display::Block);
    }
}
