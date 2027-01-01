//! Bounded HTML tokenization and a compact arena DOM for static documents.
use alloc::{
    borrow::Cow,
    string::{String, ToString},
    vec,
    vec::Vec,
};

pub const MAX_HTML: usize = 512 * 1024;
const MAX_NODES: usize = 8192;
const MAX_DEPTH: usize = 48;

pub type Id = usize;

#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<Id>,
    pub children: Vec<Id>,
}

#[derive(Debug)]
pub enum Kind {
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
    },
    Text(String),
}

impl Node {
    pub fn tag(&self) -> &str {
        match &self.kind {
            Kind::Element { tag, .. } => tag,
            Kind::Text(_) => "",
        }
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        match &self.kind {
            Kind::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str()),
            Kind::Text(_) => None,
        }
    }
}

#[derive(Debug)]
pub struct Document {
    pub nodes: Vec<Node>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limit;

fn element(tag: String, attrs: Vec<(String, String)>, parent: Option<Id>) -> Node {
    Node {
        kind: Kind::Element { tag, attrs },
        parent,
        children: Vec::new(),
    }
}

impl Document {
    fn append(&mut self, parent: Id, node: Node) -> Result<Id, Limit> {
        let id = self.nodes.len();
        if id == MAX_NODES {
            return Err(Limit);
        }
        self.nodes[parent].children.push(id);
        self.nodes.push(node);
        Ok(id)
    }

    fn text_node(&mut self, parent: Id, text: &str, unescape: bool) -> Result<(), Limit> {
        if !text.is_empty() {
            let text = if unescape {
                entities(text)
            } else {
                text.to_string()
            };
            self.append(
                parent,
                Node {
                    kind: Kind::Text(text),
                    parent: Some(parent),
                    children: Vec::new(),
                },
            )?;
        }
        Ok(())
    }

    pub fn text(&self, id: Id) -> String {
        fn collect(doc: &Document, id: Id, out: &mut String) {
            match &doc.nodes[id].kind {
                Kind::Text(text) => out.push_str(text),
                _ => {
                    for &child in &doc.nodes[id].children {
                        collect(doc, child, out);
                    }
                }
            }
        }
        let mut out = String::new();
        collect(self, id, &mut out);
        out
    }

    pub fn title(&self) -> String {
        self.nodes
            .iter()
            .position(|n| n.tag() == "title")
            .map(|id| {
                self.text(id)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Result<Self, Limit> {
        if text.len() > MAX_HTML {
            return Err(Limit);
        }
        let mut doc = Self {
            nodes: vec![element("#document".into(), Vec::new(), None)],
        };
        let mut stack = vec![0];
        let mut rest = text;
        while !rest.is_empty() {
            let parent = stack[stack.len() - 1];
            let raw = match doc.nodes[parent].tag() {
                "script" => Some(("script", false)),
                "style" => Some(("style", false)),
                "title" => Some(("title", true)),
                "textarea" => Some(("textarea", true)),
                _ => None,
            };
            if let Some((tag, unescape)) = raw {
                let end = rest
                    .match_indices("</")
                    .find_map(|(start, _)| {
                        let end = start + 2 + tag.len();
                        (rest
                            .get(start + 2..end)
                            .is_some_and(|s| s.eq_ignore_ascii_case(tag))
                            && rest
                                .as_bytes()
                                .get(end)
                                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>'))
                        .then_some(start)
                    })
                    .unwrap_or(rest.len());
                doc.text_node(parent, &rest[..end], unescape)?;
                rest = &rest[end..];
                stack.pop();
                if let Some(end) = rest.find('>') {
                    rest = &rest[end + 1..];
                } else {
                    break;
                }
                continue;
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                doc.text_node(parent, &rest[..end], true)?;
                rest = &rest[end..];
                continue;
            }
            if let Some(comment) = rest.strip_prefix("<!--") {
                rest = comment.find("-->").map_or("", |n| &comment[n + 3..]);
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                rest = rest.find('>').map_or("", |n| &rest[n + 1..]);
                continue;
            }
            let closing = rest.starts_with("</");
            let body = &rest[if closing { 2 } else { 1 }..];
            let name_len = body
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b':' | b'_'))
                .count();
            if name_len == 0 || !body.as_bytes()[0].is_ascii_alphabetic() {
                doc.text_node(parent, "<", false)?;
                rest = &rest[1..];
                continue;
            }
            let tag = body[..name_len].to_ascii_lowercase();
            let Some((attrs, remaining)) = attributes(&body[name_len..]) else {
                doc.text_node(parent, rest, true)?;
                break;
            };
            rest = remaining;
            if closing {
                if let Some(index) = stack.iter().rposition(|&id| doc.nodes[id].tag() == tag) {
                    stack.truncate(index);
                }
                continue;
            }
            let repeat_scope = match tag.as_str() {
                "li" => Some((&["li"][..], &["ol", "ul"][..])),
                "dt" | "dd" => Some((&["dt", "dd"][..], &["dl"][..])),
                "tr" => Some((&["tr"][..], &["table"][..])),
                "td" | "th" => Some((&["td", "th"][..], &["tr", "table"][..])),
                "option" => Some((&["option"][..], &["select"][..])),
                "a" => Some((&["a"][..], &[][..])),
                _ => None,
            };
            if let Some((end, stop)) = repeat_scope {
                for (i, &id) in stack.iter().enumerate().rev() {
                    let ancestor = doc.nodes[id].tag();
                    if stop.contains(&ancestor) {
                        break;
                    }
                    if end.contains(&ancestor) {
                        stack.truncate(i);
                        break;
                    }
                }
            }
            if closes_p(&tag) {
                if let Some(index) = stack.iter().rposition(|&id| doc.nodes[id].tag() == "p") {
                    stack.truncate(index);
                }
            }
            let void = matches!(
                tag.as_str(),
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "param"
                    | "source"
                    | "track"
                    | "wbr"
            );
            let parent = stack[stack.len() - 1];
            let id = doc.append(parent, element(tag, attrs, Some(parent)))?;
            if !void {
                if stack.len() == MAX_DEPTH {
                    return Err(Limit);
                }
                stack.push(id);
            }
        }
        Ok(doc)
    }
}

fn closes_p(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "div"
            | "dl"
            | "fieldset"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "ul"
    )
}

fn attributes(mut rest: &str) -> Option<(Vec<(String, String)>, &str)> {
    let mut attrs = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if let Some(after) = rest.strip_prefix('>') {
            return Some((attrs, after));
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        if end == 0 {
            rest = rest.strip_prefix('=')?;
            continue;
        }
        let name = &rest[..end];
        rest = rest[end..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
            if let Some(quote @ (b'"' | b'\'')) = rest.as_bytes().first().copied() {
                let end = rest[1..].find(quote as char)? + 1;
                value = &rest[1..end];
                rest = &rest[end + 1..];
            } else {
                let end = rest
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(rest.len());
                value = &rest[..end];
                rest = &rest[end..];
            }
        }
        if attrs.len() < 32 && name.len() <= 64 && value.len() <= 4096 {
            let name = name.to_ascii_lowercase();
            if !attrs.iter().any(|(n, _)| n == &name) {
                attrs.push((name, entities(value)));
            }
        }
    }
}

fn entities(input: &str) -> String {
    let mut rest = input;
    let mut out = String::new();
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        rest = &rest[index + 1..];
        let found = rest
            .get(..rest.len().min(32))
            .unwrap_or_else(|| {
                let mut end = rest.len().min(32);
                while !rest.is_char_boundary(end) {
                    end -= 1;
                }
                &rest[..end]
            })
            .find(';')
            .and_then(|end| {
                let value = match &rest[..end] {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => '\u{a0}',
                    "copy" => '©',
                    "reg" => '®',
                    "trade" => '™',
                    "hellip" => '…',
                    "mdash" => '—',
                    "ndash" => '–',
                    "lsquo" => '‘',
                    "rsquo" => '’',
                    "ldquo" => '“',
                    "rdquo" => '”',
                    "euro" => '€',
                    "pound" => '£',
                    "middot" => '·',
                    s if s.starts_with("#x") || s.starts_with("#X") => {
                        numeric(u32::from_str_radix(&s[2..], 16).ok()?)
                    }
                    s if s.starts_with('#') => numeric(s[1..].parse().ok()?),
                    _ => return None,
                };
                Some((end, value))
            });
        if let Some((end, value)) = found {
            out.push(value);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
        }
    }
    out.push_str(rest);
    out.replace('\0', "�")
}

const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn numeric(v: u32) -> char {
    match v {
        0 => '�',
        128..=159 => CP1252[(v - 128) as usize],
        _ => char::from_u32(v).unwrap_or('�'),
    }
}

fn sniff_charset(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    for tag in text.split('<').skip(1) {
        let is_meta =
            tag.starts_with("meta") && tag.as_bytes().get(4).is_some_and(u8::is_ascii_whitespace);
        if !is_meta {
            continue;
        }
        let tag = tag.split('>').next()?;
        if let Some((_, name)) = tag.split_once("charset") {
            let name = name
                .trim_start()
                .strip_prefix('=')?
                .trim_start()
                .trim_start_matches(['\'', '"']);
            let name = name
                .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
                .next()?;
            if !name.is_empty() {
                return Some(name.into());
            }
        }
    }
    None
}

/// UTF-8, BOM-marked UTF-16, Windows-1252/Latin-1 and Windows-1251.
pub fn decode<'a>(bytes: &'a [u8], charset: Option<&str>) -> Cow<'a, str> {
    if let Some(b) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(b);
    }
    for (bom, le) in [([0xff, 0xfe], true), ([0xfe, 0xff], false)] {
        if let Some(b) = bytes.strip_prefix(&bom) {
            let units = b.chunks(2).map(|p| {
                if p.len() != 2 {
                    0xfffd
                } else if le {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            });
            return Cow::Owned(
                char::decode_utf16(units)
                    .map(|c| c.unwrap_or('�'))
                    .collect(),
            );
        }
    }
    let label = charset
        .map(str::to_ascii_lowercase)
        .or_else(|| sniff_charset(bytes));
    const CYRILLIC: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—�™љ›њќћџ ЎўЈ¤Ґ¦§Ё©Є«¬­®Ї°±Ііґµ¶·ё№є»јЅѕї";
    match label.as_deref() {
        Some("windows-1252" | "iso-8859-1" | "latin1" | "us-ascii") => {
            Cow::Owned(bytes.iter().map(|&b| numeric(b.into())).collect())
        }
        Some("windows-1251" | "cp1251") => {
            let table: Vec<_> = CYRILLIC.chars().collect();
            Cow::Owned(
                bytes
                    .iter()
                    .map(|&b| match b {
                        0..=127 => numeric(b.into()),
                        128..=191 => table.get((b - 128) as usize).copied().unwrap_or('�'),
                        _ => numeric(0x410 + (b - 192) as u32),
                    })
                    .collect(),
            )
        }
        _ => String::from_utf8_lossy(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_lists_paragraphs_and_raw_text() {
        let doc = Document::parse("<title>A &amp; B</title><p>x<p>y<ul><li>a<b>b<li>c</ul><script>x < y</script><img src=a.png alt='a > b'>").unwrap();
        assert_eq!(doc.title(), "A & B");
        let lists: Vec<_> = doc
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.tag() == "li")
            .map(|(i, n)| (n.parent, doc.text(i)))
            .collect();
        assert_eq!(lists[0].0, lists[1].0);
        assert_eq!(lists[0].1, "ab");
        assert_eq!(lists[1].1, "c");
        assert_eq!(doc.nodes.last().unwrap().attr("alt"), Some("a > b"));
    }

    #[test]
    fn limits_and_encodings() {
        assert!(Document::parse(&"<div>".repeat(100)).is_err());
        assert_eq!(decode(b"\xef\xbb\xbfok", Some("windows-1251")), "ok");
        assert_eq!(
            decode(b"\xcf\xf0\xe8\xe2\xe5\xf2", Some("windows-1251")),
            "Привет"
        );
        assert_eq!(
            decode(b"<meta charset=windows-1252>\x80", None),
            "<meta charset=windows-1252>€"
        );
        assert_eq!(entities("&#x1f642; &#0; &wat;"), "🙂 � &wat;");
    }
}
