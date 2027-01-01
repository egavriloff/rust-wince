use alloc::{
    format,
    rc::Rc,
    string::{String, ToString},
    sync::Arc,
    vec::Vec,
};
use core::{
    fmt::Write as _,
    sync::atomic::{AtomicBool, Ordering},
};
use wince::{
    fs,
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};
use wince_http::{Error, Method, Url, read_file};
use wince_ui::{
    Action, CanvasEvent, Element, Length, Settings, Theme, button, canvas, column, label,
    password_input, row, text_input,
};
use wince_web::{form, html::Id, navigation::History};

use crate::{
    load::{self, Job, Loaded, Loader, Location},
    render::{Rendered, diagnostic, from_html},
};

struct Work {
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Finished>,
}

struct Finished {
    loader: Loader,
    result: Result<Loaded, Error>,
    report: String,
}

struct Model {
    dir: PathBuf,
    history: History<Location>,
    saved: Vec<Location>,
    address: String,
    draft: String,
    active: Option<Work>,
    pending: Option<Job>,
    loader: Option<Loader>,
    portable: bool,
    route: Option<core::net::Ipv4Addr>,
    current: Option<Rc<Rendered>>,
    overlay: Option<Rc<Rendered>>,
    menu: Vec<Location>,
    editing: Option<(Id, bool)>,
    status: String,
    report: String,
    record_paint: bool,
    details: bool,
}

impl Drop for Model {
    fn drop(&mut self) {
        if let Some(active) = &self.active {
            active.cancel.store(true, Ordering::Release);
        }
    }
}

#[derive(Clone)]
enum Msg {
    Address(String),
    Go,
    Back,
    Forward,
    Reload,
    Home,
    Menu,
    Bookmarks,
    Bookmark,
    Source,
    Details,
    Return,
    Up,
    Down,
    Page(CanvasEvent),
    Close,
}

impl Model {
    fn schedule(&mut self, job: Job) {
        self.address = edit_text(&job.location.display());
        self.editing = None;
        self.overlay = None;
        self.details = false;
        self.record_paint = false;
        self.status = "Loading…".into();
        self.pending = Some(job);
        if let Some(active) = &self.active {
            active.cancel.store(true, Ordering::Release);
        } else {
            self.start();
        }
    }

    fn start(&mut self) {
        let Some(job) = self.pending.take() else {
            return;
        };
        let Some(loader) = self.loader.take() else {
            self.status = "Network worker unavailable".into();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let fallback_dir = self.dir.clone();
        match thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut loader = loader;
                let mut report = String::new();
                let result = loader.load(job, &flag, &mut report);
                Finished {
                    loader,
                    result,
                    report,
                }
            }) {
            Ok(handle) => self.active = Some(Work { cancel, handle }),
            Err(err) => {
                self.loader = Some(Loader::new(fallback_dir, self.route, self.portable));
                self.status = format!("Cannot start worker: {err}");
            }
        }
    }

    fn open(&mut self, location: Location) {
        if let (Location::Web(next), Some(rendered)) = (&location, &self.current) {
            if let Location::Web(old) = &rendered.loaded.location {
                if next.same_origin(old)
                    && next.target() == old.target()
                    && next.fragment() != old.fragment()
                {
                    self.history.push(location.clone());
                    self.address = edit_text(&location.display());
                    self.overlay = None;
                    rendered.jump(next.fragment());
                    return;
                }
            }
        }
        self.history.push(location.clone());
        self.schedule(Job::get(location));
    }

    fn stop(&mut self) {
        self.pending = None;
        if let Some(active) = &self.active {
            active.cancel.store(true, Ordering::Release);
        }
        self.status = "Stopped".into();
    }

    fn rendered(&self) -> Option<&Rc<Rendered>> {
        self.overlay.as_ref().or(self.current.as_ref())
    }

    fn close_overlay(&mut self) {
        self.overlay = None;
        self.details = false;
        self.menu.clear();
        if let Some(current) = &self.current {
            self.status = current.loaded.status.clone();
        }
    }

    fn show_menu(&mut self, saved: bool) {
        self.editing = None;
        self.details = false;
        self.menu = if saved {
            self.saved.clone()
        } else {
            self.history.visited().take(32).cloned().collect()
        };
        let title = if saved { "Bookmarks" } else { "History" };
        let mut html = format!("<title>{title}</title><body><h2>{title}</h2><ul>");
        for (i, p) in self.menu.iter().enumerate() {
            let _ = write!(
                html,
                "<li><a href='#' data-entry='{i}'>{}</a></li>",
                load::escape(&p.display())
            );
        }
        if self.menu.is_empty() {
            html.push_str("<li>No entries</li>");
        }
        html.push_str("</ul></body>");
        self.overlay = Some(Rc::new(from_html(&html)));
    }

    fn bookmark(&mut self) {
        let Some(rendered) = &self.current else {
            return;
        };
        let loc = rendered.loaded.location.clone();
        if self.saved.contains(&loc) {
            self.saved.retain(|p| p != &loc);
            self.status = "Bookmark removed".into();
        } else {
            if self.saved.len() == 32 {
                self.saved.pop();
            }
            self.saved.insert(0, loc);
            self.status = "Bookmarked".into();
        }
        let text = self
            .saved
            .iter()
            .map(Location::display)
            .collect::<Vec<_>>()
            .join("\n");
        if let Err(e) = fs::write(self.dir.join("browser-bookmarks.txt"), text) {
            self.status = format!("Bookmark write: {e}");
        }
    }

    fn canvas(&mut self, event: CanvasEvent) -> Action {
        let Some(rendered) = self.rendered().cloned() else {
            return Action::None;
        };
        let CanvasEvent::Tap { x, y } = event else {
            if let CanvasEvent::Scroll(delta) = event {
                rendered.scroll(delta);
            }
            return Action::None;
        };
        let Some(id) = rendered.hit(x, y) else {
            return Action::None;
        };
        let node = &rendered.loaded.document.nodes[id];
        if let Some(entry) = node
            .attr("data-entry")
            .and_then(|i| i.parse::<usize>().ok())
        {
            if self.overlay.is_some() {
                if let Some(location) = self.menu.get(entry).cloned() {
                    self.open(location);
                }
                return Action::Focus("page");
            }
        }
        if let Some(href) = node.attr("href") {
            let url = if let Some(base) = &rendered.loaded.base {
                base.resolve(href)
            } else {
                Url::parse(href)
            };
            match url {
                Ok(url) => self.open(Location::Web(url)),
                Err(_) => self.status = "Unsupported or invalid link".into(),
            }
            return Action::Focus("page");
        }
        let mut fields = rendered.fields.borrow_mut();
        let Some(field) = fields.get(id) else {
            return Action::None;
        };
        if field.disabled {
            self.status = "Control is disabled".into();
            return Action::None;
        }
        match field.kind {
            form::Kind::Text | form::Kind::Password => {
                let password = field.kind == form::Kind::Password;
                self.editing = Some((id, password));
                self.draft = edit_text(&field.value);
                self.status = "Edit field and tap Set".into();
                return Action::Focus(if password { "secret" } else { "field" });
            }
            form::Kind::Submit => {
                let Some(submit) = fields.submit(&rendered.loaded.document, id) else {
                    self.status = "Unsupported form submission".into();
                    return Action::None;
                };
                let base = rendered.loaded.base.as_ref();
                let result = if submit.action.is_empty() {
                    match &rendered.loaded.location {
                        Location::Web(url) => Ok(url.clone()),
                        _ => Err(wince_web::url::InvalidUrl),
                    }
                } else if let Some(base) = base {
                    base.resolve(&submit.action)
                } else {
                    Url::parse(&submit.action)
                };
                let Ok(mut url) = result else {
                    self.status = "Invalid form destination".into();
                    return Action::None;
                };
                let secure = matches!(&rendered.loaded.location,Location::Web(old) if old.secure());
                if (secure || submit.private) && !url.secure() {
                    self.status = "Secure form requires an HTTPS destination".into();
                    return Action::None;
                }
                if submit.private
                    && !matches!(&rendered.loaded.location,Location::Web(old) if old.same_origin(&url))
                {
                    self.status = "Password form requires the same HTTPS origin".into();
                    return Action::None;
                }
                if !submit.post {
                    let Ok(get) = Url::parse(&submit.get_reference(&url.to_string())) else {
                        self.status = "Form URL exceeds the supported size".into();
                        return Action::None;
                    };
                    url = get;
                }
                let location = Location::Web(url);
                self.history.push(location.clone());
                self.schedule(Job {
                    location,
                    method: if submit.post {
                        Method::Post
                    } else {
                        Method::Get
                    },
                    body: if submit.post {
                        submit.data.into_bytes()
                    } else {
                        Vec::new()
                    },
                    require_https: secure || submit.private,
                });
            }
            _ => {
                fields.activate(id);
                drop(fields);
                rendered.reflow();
            }
        }
        Action::Focus("page")
    }

    fn finish_edit(&mut self) {
        if let Some((id, _)) = self.editing.take() {
            if let Some(rendered) = &self.current {
                rendered
                    .fields
                    .borrow_mut()
                    .set_text(id, core::mem::take(&mut self.draft));
                rendered.reflow();
                self.status = rendered.loaded.status.clone();
            }
        }
    }

    fn flush_report(&mut self) {
        let _ = writeln!(self.report, "Report written by WinCE Browser");
        if let Err(err) = fs::write(self.dir.join("browser-report.txt"), &self.report) {
            self.status = format!("Report write: {err}");
        }
    }
}

fn edit_text(value: &str) -> String {
    let mut units = 0;
    value
        .chars()
        .filter(|c| !c.is_control())
        .take_while(|c| {
            units += c.len_utf16();
            units <= 128
        })
        .collect()
}

fn label_text(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).take(72).collect()
}

fn update(m: &mut Model, msg: Msg) -> Action {
    match msg {
        Msg::Address(text) => {
            if m.editing.is_some() {
                m.draft = text;
            } else {
                m.address = text;
            }
        }
        Msg::Go => {
            if m.editing.is_some() {
                m.finish_edit();
            } else {
                match Location::typed(&m.address) {
                    Ok(location) => m.open(location),
                    Err(error) => m.status = error.into(),
                }
            }
            return Action::Focus("page");
        }
        Msg::Back => {
            if m.overlay.is_some() {
                m.close_overlay();
            } else if let Some(location) = m.history.back().cloned() {
                m.schedule(Job::get(location));
            }
        }
        Msg::Forward => {
            if let Some(location) = m.history.forward().cloned() {
                m.schedule(Job::get(location));
            }
        }
        Msg::Reload => {
            if m.active.is_some() {
                m.stop();
            } else {
                m.schedule(Job::get(m.history.current().clone()));
            }
        }
        Msg::Home => m.open(Location::Home),
        Msg::Menu => m.show_menu(false),
        Msg::Bookmarks => m.show_menu(true),
        Msg::Bookmark => m.bookmark(),
        Msg::Source => {
            if let Some(rendered) = &m.current {
                let mut end = rendered.loaded.source.len().min(64 * 1024);
                while !rendered.loaded.source.is_char_boundary(end) {
                    end -= 1;
                }
                m.overlay = Some(Rc::new(diagnostic(
                    "HTML source",
                    &rendered.loaded.source[..end],
                )));
            }
        }
        Msg::Details => {
            if let Some((layout, paint)) = m
                .current
                .as_ref()
                .and_then(|r| r.timing.get())
                .filter(|_| m.record_paint)
            {
                let _ = writeln!(m.report, "layout_ms={layout} rendering_ms={paint}");
                m.record_paint = false;
            }
            load::memory(&mut m.report, "details");
            m.flush_report();
            m.details = true;
            m.overlay = Some(Rc::new(diagnostic("Connection report", &m.report)));
        }
        Msg::Return => m.close_overlay(),
        Msg::Up => {
            if let Some(r) = m.rendered() {
                r.scroll(-160);
            }
        }
        Msg::Down => {
            if let Some(r) = m.rendered() {
                r.scroll(160);
            }
        }
        Msg::Page(event) => return m.canvas(event),
        Msg::Close => return Action::Close,
    }
    Action::None
}

fn poll(m: &mut Model) -> Option<Action> {
    if m.active
        .as_ref()
        .is_some_and(|job| job.handle.is_finished())
    {
        let work = m.active.take()?;
        let discarded = work.cancel.load(Ordering::Acquire);
        match work.handle.join() {
            Ok(done) => {
                m.loader = Some(done.loader);
                if !discarded {
                    m.report = done.report;
                    match done.result {
                        Ok(data) => {
                            m.history.replace(data.location.clone());
                            m.address = edit_text(&data.location.display());
                            m.status = data.status.clone();
                            m.current = Some(Rc::new(Rendered::new(data)));
                            m.record_paint = true;
                        }
                        Err(err) => {
                            m.status = format!("{err}");
                            m.current = Some(Rc::new(diagnostic("Page load failed", &m.status)));
                            m.flush_report();
                        }
                    }
                }
            }
            Err(err) => m.status = format!("Worker failed: {err:?}"),
        }
        if m.pending.is_some() {
            m.start();
        }
        return Some(Action::None);
    }
    if m.record_paint {
        if let Some((layout, paint)) = m.current.as_ref().and_then(|r| r.timing.get()) {
            let _ = writeln!(m.report, "layout_ms={layout} rendering_ms={paint}");
            m.record_paint = false;
            m.flush_report();
        }
    }
    None
}

fn fill_button(text: &str, msg: Msg) -> Element<Msg> {
    button(text, msg).width(Length::Fill)
}

fn view(m: &Model) -> Element<Msg> {
    let selected = m.rendered().cloned();
    let (entry, go) = if let Some((_, secret)) = m.editing {
        let field = if secret {
            password_input(&m.draft, Msg::Address).key("secret")
        } else {
            text_input(&m.draft, Msg::Address).key("field")
        };
        (field, "Set")
    } else {
        (text_input(&m.address, Msg::Address).key("address"), "Go")
    };
    let title = m
        .rendered()
        .map(|r| label_text(&r.loaded.document.title()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "WinCE Browser".into());
    let mut rows = alloc::vec![
        row([entry, button(go, Msg::Go).key("go")]).spacing(3),
        row([
            fill_button("Back", Msg::Back).enabled(m.history.can_back() || m.overlay.is_some()),
            fill_button("Next", Msg::Forward).enabled(m.history.can_forward()),
            fill_button(
                if m.active.is_some() { "Stop" } else { "Reload" },
                Msg::Reload
            ),
            fill_button("Home", Msg::Home),
            fill_button("History", Msg::Menu),
            fill_button("Exit", Msg::Close),
        ])
        .spacing(3),
        row([
            fill_button("Marks", Msg::Bookmarks),
            fill_button("Mark", Msg::Bookmark),
            fill_button("Info", Msg::Details),
            fill_button(
                if m.overlay.is_some() {
                    "Page"
                } else {
                    "Source"
                },
                if m.overlay.is_some() {
                    Msg::Return
                } else {
                    Msg::Source
                }
            ),
            fill_button("Up", Msg::Up),
            fill_button("Down", Msg::Down),
        ])
        .spacing(3),
        label(title),
        label(label_text(&m.status)),
    ];
    rows.push(
        canvas(
            move |p| selected.as_ref().map_or(Ok(()), |r| r.draw(p)),
            Msg::Page,
        )
        .key("page"),
    );
    column(rows).spacing(2)
}

pub fn run() {
    let result = wince::env::current_exe();
    let dir = match result.as_ref().ok().and_then(|p| p.parent()) {
        Some(dir) => dir.to_path_buf(),
        None => {
            wince::message_box("Browser could not locate its installation directory.");
            return;
        }
    };
    let mut portable = false;
    let mut route = None;
    let mut start = Location::Home;
    if let Ok(args) = wince::env::args() {
        let mut args = args.skip(1);
        while let Some(arg) = args.next() {
            if arg == "--fixture-ip" {
                route = args.next().and_then(|s| s.parse().ok());
            } else if arg == "--portable" {
                portable = true;
            } else if let Ok(loc) = Location::typed(&arg) {
                start = loc;
            }
        }
    }
    let mut loader = Loader::new(dir.clone(), route, portable);
    let mut report = String::new();
    if let Err(error) = loader.check_runtime(&mut report) {
        let _ = writeln!(report, "{error}");
        let _ = fs::write(dir.join("browser-report.txt"), &report);
        wince::message_box(&format!("WinCE Browser requires WinCE Runtime. {error}"));
        return;
    }
    let mut model = initial(dir, loader, route, portable);
    model.report = report;
    let _ = fs::write(model.dir.join("browser-report.txt"), &model.report);
    model.open(start);
    let settings = Settings {
        title: "WinCE Browser",
        theme: Theme {
            font: wince_ui::Font::Face {
                name: "Tahoma",
                height: 18,
            },
            target: 35,
            editor_height: 35,
            inset: 4,
            gap: 3,
            margin: 0,
            bottom_clearance: 34,
            ..Theme::default()
        },
    };
    let hooks = wince_ui::Hooks {
        interval_ms: |m: &Model| (m.active.is_some() || m.record_paint).then_some(70),
        poll,
    };
    if let Err(error) = wince_ui::run_with_hooks(settings, model, update, view, hooks) {
        wince::message_box(&format!("Browser UI error: {error:?}"));
    }
}

fn initial(
    dir: PathBuf,
    loader: Loader,
    route: Option<core::net::Ipv4Addr>,
    portable: bool,
) -> Model {
    let saved = read_file(Path::new(&dir.join("browser-bookmarks.txt")), 64 * 1024)
        .ok()
        .map_or_else(Vec::new, |bytes| {
            String::from_utf8_lossy(&bytes)
                .lines()
                .filter_map(Location::stored)
                .take(32)
                .collect()
        });
    Model {
        dir,
        history: History::new(Location::Home),
        saved,
        address: "home".into(),
        draft: String::new(),
        active: None,
        pending: None,
        loader: Some(loader),
        route,
        portable,
        current: None,
        overlay: None,
        menu: Vec::new(),
        editing: None,
        status: String::new(),
        report: String::new(),
        record_paint: false,
        details: false,
    }
}
