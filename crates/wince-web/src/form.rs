//! Simple browser form controls and URL-encoded successful entries.
use crate::html::{Document, Id};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Text,
    Password,
    Hidden,
    Check,
    Radio,
    Select,
    Submit,
}

pub struct Field {
    pub id: Id,
    pub form: Option<Id>,
    pub kind: Kind,
    pub value: String,
    pub checked: bool,
    pub disabled: bool,
    name: String,
    options: Vec<(String, String)>,
    option: usize,
}

#[derive(Default)]
pub struct Fields(Vec<Field>);

fn ancestor(doc: &Document, id: Id, tag: &str) -> Option<Id> {
    let mut next = doc.nodes[id].parent;
    while let Some(p) = next {
        if doc.nodes[p].tag() == tag {
            return Some(p);
        }
        next = doc.nodes[p].parent;
    }
    None
}

impl Fields {
    pub fn from(doc: &Document) -> Self {
        let mut fields = Vec::new();
        for (id, node) in doc.nodes.iter().enumerate() {
            if fields.len() == 128 {
                break;
            }
            let typ = node.attr("type").unwrap_or("").to_ascii_lowercase();
            let kind = match (node.tag(), typ.as_str()) {
                ("input", "hidden") => Kind::Hidden,
                ("input", "password") => Kind::Password,
                ("input", "checkbox") => Kind::Check,
                ("input", "radio") => Kind::Radio,
                ("input", "submit") | ("button", "submit" | "") => Kind::Submit,
                ("input", "text" | "" | "search" | "email" | "url" | "tel" | "number")
                | ("textarea", _) => Kind::Text,
                ("select", _) => Kind::Select,
                _ => continue,
            };
            let mut field = Field {
                id,
                form: ancestor(doc, id, "form"),
                kind,
                value: node
                    .attr("value")
                    .unwrap_or(if matches!(kind, Kind::Check | Kind::Radio) {
                        "on"
                    } else {
                        ""
                    })
                    .into(),
                checked: node.attr("checked").is_some(),
                disabled: node.attr("disabled").is_some()
                    || ancestor(doc, id, "fieldset")
                        .is_some_and(|p| doc.nodes[p].attr("disabled").is_some()),
                name: node.attr("name").unwrap_or("").into(),
                options: Vec::new(),
                option: 0,
            };
            if node.tag() == "textarea" {
                field.value = doc.text(id).chars().take(4096).collect();
            }
            if kind == Kind::Select {
                for (i, n) in doc.nodes.iter().enumerate().skip(id + 1) {
                    if n.tag() != "option"
                        || n.attr("disabled").is_some()
                        || ancestor(doc, i, "select") != Some(id)
                    {
                        continue;
                    }
                    if field.options.len() == 64 {
                        break;
                    }
                    let text = doc.text(i).trim().chars().take(256).collect::<String>();
                    let val = n
                        .attr("value")
                        .map(String::from)
                        .unwrap_or_else(|| text.clone());
                    if n.attr("selected").is_some() {
                        field.option = field.options.len();
                    }
                    field.options.push((val, text));
                }
                field.value = field
                    .options
                    .get(field.option)
                    .map(|p| p.0.clone())
                    .unwrap_or_default();
            }
            if kind == Kind::Radio && field.checked && !field.name.is_empty() {
                for other in &mut fields {
                    let other: &mut Field = other;
                    if other.kind == Kind::Radio
                        && other.form == field.form
                        && other.name == field.name
                    {
                        other.checked = false;
                    }
                }
            }
            fields.push(field);
        }
        Self(fields)
    }

    pub fn get(&self, id: Id) -> Option<&Field> {
        self.0.iter().find(|f| f.id == id)
    }

    pub fn label(&self, doc: &Document, id: Id) -> Option<String> {
        let f = self.get(id)?;
        let text = match f.kind {
            Kind::Hidden => return None,
            Kind::Submit if doc.nodes[id].tag() == "button" => doc.text(id),
            Kind::Submit if f.value.is_empty() => "Submit".into(),
            Kind::Password => "•".repeat(f.value.chars().count().min(64)),
            Kind::Check | Kind::Radio => if f.checked { "✓" } else { " " }.into(),
            Kind::Select => f
                .options
                .get(f.option)
                .map(|p| p.1.clone())
                .unwrap_or_default(),
            _ => f.value.clone(),
        };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(if text.is_empty() {
            "          ".into()
        } else {
            text.chars().take(70).collect()
        })
    }

    pub fn set_text(&mut self, id: Id, text: String) {
        if let Some(f) = self
            .0
            .iter_mut()
            .find(|f| f.id == id && !f.disabled && matches!(f.kind, Kind::Text | Kind::Password))
        {
            f.value = text.chars().take(512).collect();
        }
    }

    pub fn activate(&mut self, id: Id) {
        let Some(index) = self.0.iter().position(|f| f.id == id && !f.disabled) else {
            return;
        };
        let selected = &mut self.0[index];
        match selected.kind {
            Kind::Check => selected.checked = !selected.checked,
            Kind::Radio => {
                let name = selected.name.clone();
                let form = selected.form;
                if !name.is_empty() {
                    for f in &mut self.0 {
                        if f.kind == Kind::Radio && f.name == name && f.form == form {
                            f.checked = f.id == id;
                        }
                    }
                } else {
                    self.0[index].checked = true;
                }
            }
            Kind::Select if !selected.options.is_empty() => {
                selected.option = (selected.option + 1) % selected.options.len();
                selected.value = selected.options[selected.option].0.clone();
            }
            _ => {}
        }
    }

    pub fn submit(&self, doc: &Document, id: Id) -> Option<Submission> {
        let button = self.get(id)?;
        let form = button.form?;
        if button.disabled || button.kind != Kind::Submit {
            return None;
        }
        let node = &doc.nodes[form];
        if node
            .attr("enctype")
            .is_some_and(|v| !v.eq_ignore_ascii_case("application/x-www-form-urlencoded"))
        {
            return None;
        }
        let mut data = String::new();
        let post = node
            .attr("method")
            .is_some_and(|s| s.eq_ignore_ascii_case("post"));
        for f in self
            .0
            .iter()
            .filter(|f| f.form == Some(form) && !f.disabled && !f.name.is_empty())
        {
            if f.kind == Kind::Submit && f.id != id
                || matches!(f.kind, Kind::Check | Kind::Radio) && !f.checked
                || f.kind == Kind::Select && f.options.is_empty()
            {
                continue;
            }
            // Passwords may only be submitted via POST. The frontend also
            // requires a secure destination for a password submission.
            if f.kind == Kind::Password && !post {
                return None;
            }
            if !data.is_empty() {
                data.push('&');
            }
            encode(&f.name, &mut data);
            data.push('=');
            encode(&f.value, &mut data);
            if data.len() > 16 * 1024 {
                return None;
            }
        }
        Some(Submission {
            action: node.attr("action").unwrap_or("").to_string(),
            post,
            private: self
                .0
                .iter()
                .any(|f| f.form == Some(form) && f.kind == Kind::Password && !f.disabled),
            data,
        })
    }
}

pub struct Submission {
    pub action: String,
    pub post: bool,
    pub private: bool,
    pub data: String,
}

impl Submission {
    pub fn get_reference(&self, destination: &str) -> String {
        let (base, fragment) = destination
            .split_once('#')
            .map_or((destination, None), |(a, b)| (a, Some(b)));
        let path = base.split_once('?').map_or(base, |(p, _)| p);
        let mut out = format!("{path}?{}", self.data);
        if let Some(fragment) = fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

fn encode(s: &str, out: &mut String) {
    for b in s.bytes() {
        match b {
            b' ' => out.push('+'),
            b if b.is_ascii_alphanumeric() || b"*-._".contains(&b) => out.push(char::from(b)),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn serializes_successful_controls() {
        let doc=Document::parse("<form action='/query?old=1'><input name=q value='a &amp; b'><input type=checkbox name=one><input disabled name=no><select name=pick><option>x<option selected value=y>Yes</select><button name=go value=Y>Go</button></form>").unwrap();
        let mut fields = Fields::from(&doc);
        let check = fields.0.iter().find(|f| f.kind == Kind::Check).unwrap().id;
        fields.activate(check);
        let button = fields.0.iter().find(|f| f.kind == Kind::Submit).unwrap().id;
        let submit = fields.submit(&doc, button).unwrap();
        assert_eq!(
            submit.get_reference(&submit.action),
            "/query?q=a+%26+b&one=on&pick=y&go=Y"
        );
    }
}
