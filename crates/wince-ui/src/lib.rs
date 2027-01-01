//! Small event-driven Windows CE UI. See docs/ui-gallery.md for platform limits.
#![no_std]
extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
mod layout;
mod native;
pub use layout::Rect;
pub use native::{Painter, run, run_with_hooks};

/// Optional UI-thread polling for background work. The interval is sampled
/// between events. Return None to wait indefinitely for input.
pub struct Hooks<S> {
    pub interval_ms: fn(&S) -> Option<u32>,
    pub poll: fn(&mut S) -> Option<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasEvent {
    Tap { x: i32, y: i32 },
    Scroll(i32),
}
type Draw = Rc<dyn Fn(&mut Painter<'_>) -> Result<()>>;

/// Opaque red, green and blue components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    DefaultGui,
    System,
    /// Request a font cell height in device pixels. GDI can substitute the face.
    Face {
        name: &'static str,
        height: u8,
    },
}

/// Provisional VGA theme. All dimensions are client pixels.
#[derive(Clone, Copy)]
pub struct Theme {
    pub surface: Color,
    pub face: Color,
    pub text: Color,
    pub border: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub disabled: Color,
    pub font: Font,
    pub margin: u8,
    pub gap: u8,
    pub inset: u8,
    pub target: u8,
    pub editor_height: u8,
    pub checkbox_height: u8,
    /// Reserve a strip at the client bottom for an overlaid shell control.
    pub bottom_clearance: u8,
    pub line: u8,
    pub focus_line: u8,
    pub check_size: u8,
    pub mark_inset: u8,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            surface: Color(246, 246, 246),
            face: Color(225, 227, 229),
            text: Color(25, 29, 32),
            border: Color(120, 126, 131),
            accent: Color(24, 83, 132),
            on_accent: Color(255, 255, 255),
            disabled: Color(136, 140, 144),
            font: Font::Face {
                name: "Tahoma",
                height: 24,
            },
            margin: 10,
            gap: 6,
            inset: 6,
            target: 56,
            editor_height: 52,
            checkbox_height: 44,
            bottom_clearance: 0,
            line: 1,
            focus_line: 2,
            check_size: 28,
            mark_inset: 5,
        }
    }
}
pub struct Settings {
    pub title: &'static str,
    pub theme: Theme,
}
impl Settings {
    pub fn new(title: &'static str) -> Self {
        Self {
            title,
            theme: Theme::default(),
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum UiError {
    Busy,
    InvalidView,
    QueueFull,
    InvalidText,
    Quit(i32),
    /// Operation and optional meaningful last error.
    Native(&'static str, Option<u32>),
    /// Primary error, if any, followed by the failed cleanup.
    Cleanup(
        Option<alloc::boxed::Box<UiError>>,
        alloc::boxed::Box<UiError>,
    ),
}
type Result<T> = core::result::Result<T, UiError>;
pub enum Action {
    None,
    Focus(&'static str),
    Close,
}
#[derive(Clone, Copy, Default)]
pub enum Length {
    #[default]
    Shrink,
    Fill,
    Px(u16),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Row,
    Column,
    Container,
    Label,
    Button,
    Check(bool),
    Edit,
    Password,
    Canvas,
}
enum Handler<M> {
    None,
    Press(M),
    Toggle(fn(bool) -> M),
    Change(fn(String) -> M),
    Canvas(fn(CanvasEvent) -> M),
}
/// Owned view description. Use stable keys when siblings may be reordered.
pub struct Element<M> {
    kind: Kind,
    text: Vec<u16>,
    handler: Handler<M>,
    children: Vec<Self>,
    key: Option<&'static str>,
    width: Length,
    gap: Option<u8>,
    padding: u8,
    enabled: bool,
    centered: bool,
    size: (i32, i32),
    draw: Option<Draw>,
}
impl<M> Element<M> {
    fn new(kind: Kind, text: &str, handler: Handler<M>) -> Self {
        Self {
            kind,
            text: text.encode_utf16().collect(),
            handler,
            children: Vec::new(),
            key: None,
            width: Length::Shrink,
            gap: None,
            padding: 0,
            enabled: true,
            centered: false,
            size: (0, 0),
            draw: None,
        }
    }
    /// Center label text horizontally in the allocated width.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }
    pub fn padding(mut self, px: u8) -> Self {
        self.padding = px;
        self
    }
    pub fn spacing(mut self, px: u8) -> Self {
        self.gap = Some(px);
        self
    }
    pub fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }
    /// Disables activation of a button or checkbox.
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}
pub fn label<M>(s: impl AsRef<str>) -> Element<M> {
    Element::new(Kind::Label, s.as_ref(), Handler::None)
}
pub fn button<M>(s: &str, msg: M) -> Element<M> {
    Element::new(Kind::Button, s, Handler::Press(msg))
}
pub fn checkbox<M>(s: &str, value: bool, change: fn(bool) -> M) -> Element<M> {
    Element::new(Kind::Check(value), s, Handler::Toggle(change))
}
/// One single-line field per root. Supply a stable key and at most 128 UTF-16 units.
pub fn text_input<M>(s: &str, change: fn(String) -> M) -> Element<M> {
    Element::new(Kind::Edit, s, Handler::Change(change)).width(Length::Fill)
}
/// Masked native single-line input, with the same limits as text_input.
pub fn password_input<M>(s: &str, change: fn(String) -> M) -> Element<M> {
    Element::new(Kind::Password, s, Handler::Change(change)).width(Length::Fill)
}

/// A single custom viewport as the last child of the root column. The
/// toolkit supplies the remaining client area and clips all drawing there.
pub fn canvas<M>(
    paint: impl Fn(&mut Painter<'_>) -> Result<()> + 'static,
    event: fn(CanvasEvent) -> M,
) -> Element<M> {
    let mut node = Element::new(Kind::Canvas, "", Handler::Canvas(event)).width(Length::Fill);
    node.draw = Some(Rc::new(paint));
    node
}

fn group<M>(kind: Kind, children: impl IntoIterator<Item = Element<M>>) -> Element<M> {
    let mut node = Element::new(kind, "", Handler::None);
    node.children = children.into_iter().collect();
    node.width(Length::Fill)
}
pub fn row<M>(children: impl IntoIterator<Item = Element<M>>) -> Element<M> {
    group(Kind::Row, children)
}
pub fn column<M>(children: impl IntoIterator<Item = Element<M>>) -> Element<M> {
    group(Kind::Column, children)
}
pub fn container<M>(child: Element<M>) -> Element<M> {
    group(Kind::Container, [child])
}
