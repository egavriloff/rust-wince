#![cfg_attr(target_arch = "arm", no_std)]
#![cfg_attr(not(test), no_main)]
extern crate alloc;

use alloc::{format, string::String};
use wince_ui::{
    Action, Element, Length, button, checkbox, column, container, label, row, text_input,
};

#[derive(Default)]
struct Model {
    count: i32,
    tens: bool,
    name: String,
}

#[derive(Clone)]
enum Msg {
    Plus,
    Minus,
    Tens(bool),
    Name(String),
    Reset,
    Close,
}

fn update(m: &mut Model, msg: Msg) -> Action {
    let step = if m.tens { 10 } else { 1 };
    match msg {
        Msg::Plus => m.count = m.count.saturating_add(step),
        Msg::Minus => m.count = m.count.saturating_sub(step),
        Msg::Tens(on) => m.tens = on,
        Msg::Name(s) => m.name = s,
        Msg::Close => return Action::Close,
        Msg::Reset => *m = Model::default(),
    }
    Action::None
}

fn counter(m: &Model) -> Element<Msg> {
    column([
        label("Counter"),
        row([
            button("-", Msg::Minus).key("minus"),
            label(format!("{}", m.count)).centered().width(Length::Fill),
            button("+", Msg::Plus).key("plus"),
        ]),
        checkbox("Step by 10", m.tens, Msg::Tens).key("step"),
    ])
}
fn editor(m: &Model) -> Element<Msg> {
    column([label("Name"), text_input(&m.name, Msg::Name).key("name")])
}
fn actions(m: &Model) -> Element<Msg> {
    row([
        button("Reset", Msg::Reset)
            .key("reset")
            .width(Length::Fill)
            .enabled(m.count != 0 || m.tens || !m.name.is_empty()),
        button("Close", Msg::Close).key("close").width(Length::Fill),
    ])
}
fn theme() -> wince_ui::Theme {
    wince_ui::Theme {
        bottom_clearance: 36,
        ..Default::default()
    }
}
fn view(m: &Model) -> Element<Msg> {
    container(column([counter(m), editor(m), actions(m)]).spacing(theme().gap))
        .padding(theme().margin)
}

#[cfg(not(test))]
#[wince::main]
fn main() {
    let settings = wince_ui::Settings {
        title: "Widget gallery",
        theme: theme(),
    };
    if let Err(error) = wince_ui::run(settings, Model::default(), update, view) {
        wince::message_box(&format!("Gallery error: {error:?}"));
        wince::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counter_and_reset() {
        let mut m = Model::default();
        for msg in [
            Msg::Plus,
            Msg::Plus,
            Msg::Minus,
            Msg::Name("José".into()),
            Msg::Tens(true),
            Msg::Plus,
        ] {
            assert!(matches!(update(&mut m, msg), Action::None));
        }
        assert_eq!(m.count, 11);
        assert_eq!(m.name, "José");
        let _ = view(&m);
        update(&mut m, Msg::Reset);
        assert_eq!(m.count, 0);
        assert!(!m.tens);
        assert!(m.name.is_empty());
        assert!(matches!(update(&mut m, Msg::Close), Action::Close));
    }
    #[test]
    fn step_saturates() {
        let mut m = Model {
            count: i32::MAX,
            tens: true,
            ..Model::default()
        };
        update(&mut m, Msg::Plus);
        assert_eq!(m.count, i32::MAX);
        m.count = i32::MIN;
        update(&mut m, Msg::Minus);
        assert_eq!(m.count, i32::MIN);
    }
}
