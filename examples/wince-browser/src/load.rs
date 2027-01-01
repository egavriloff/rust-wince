use alloc::{
    format,
    string::{String, ToString},
    sync::Arc,
    vec::Vec,
};
use core::{fmt::Write as _, net::Ipv4Addr, sync::atomic::AtomicBool};
use wince::path::PathBuf;
use wince_http::{Client, Error, Method, Received, Request, Url, check, read_file, ticks};
use wince_web::{
    css::Sheet,
    html::{self, Document, Id},
    image,
};

const HTML_WIRE: usize = 512 * 1024;
const CSS_WIRE: usize = 96 * 1024;
const IMAGE_WIRE: usize = 768 * 1024;
const CACHE_BYTES: usize = 4 * 1024 * 1024;
const SUBRESOURCE_MAX: usize = 24;
const PAGE_MS: u32 = 75_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Location {
    Home,
    Local(PathBuf),
    Web(Url),
}

impl Location {
    pub fn display(&self) -> String {
        match self {
            Self::Home => "home".into(),
            Self::Local(p) => p.to_string_lossy().into_owned(),
            Self::Web(url) => url.to_string(),
        }
    }

    pub fn typed(s: &str) -> Result<Self, &'static str> {
        let s = s.trim();
        if s == "home" {
            return Ok(Self::Home);
        }
        if s.starts_with('\\') && !s.starts_with("\\\\") {
            let path = PathBuf::from(s);
            if path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("htm") || ext.eq_ignore_ascii_case("html")
            }) {
                return Ok(Self::Local(path));
            }
            return Err("Enter an absolute CE path ending in .htm or .html.");
        }
        let url = if s.contains("://") {
            Url::parse(s)
        } else {
            Url::parse(&format!("https://{s}"))
        };
        url.map(Self::Web)
            .map_err(|_| "Enter an HTTP or HTTPS address.")
    }

    pub fn stored(s: &str) -> Option<Self> {
        Self::typed(s).ok()
    }
}

pub struct Job {
    pub location: Location,
    pub method: Method,
    pub body: Vec<u8>,
    pub require_https: bool,
}
impl Job {
    pub fn get(location: Location) -> Self {
        Self {
            location,
            method: Method::Get,
            body: Vec::new(),
            require_https: false,
        }
    }
}

pub struct Loaded {
    pub location: Location,
    pub source: String,
    pub document: Document,
    pub css: Sheet,
    pub images: Vec<(Id, Arc<Bitmap>)>,
    pub base: Option<Url>,
    pub status: String,
}

pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub bgrx: Vec<u8>,
}
impl Bitmap {
    fn new(img: image::Image) -> Self {
        let image::Image {
            width,
            height,
            rgba: mut bgrx,
        } = img;
        for pixel in bgrx.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
            }
            pixel.swap(0, 2);
            pixel[3] = 0;
        }
        Self {
            width,
            height,
            bgrx,
        }
    }
}

pub struct Loader {
    dir: PathBuf,
    client: Client,
}

impl Loader {
    pub fn new(dir: PathBuf, route: Option<Ipv4Addr>, portable: bool) -> Self {
        let mut client = if portable {
            // SAFETY: the operator explicitly selected a trusted portable deployment.
            unsafe { Client::new(dir.join("wince-tls.dll"), dir.join("ca-bundle.pem")) }
        } else {
            Client::installed()
        };
        if let Some(ip) = route {
            client.route = Some(("tls.example.test".into(), ip));
        }
        Self { dir, client }
    }

    pub fn check_runtime(&mut self, log: &mut String) -> Result<(), Error> {
        self.client.check_runtime(log)
    }

    pub fn load(
        &mut self,
        job: Job,
        cancel: &AtomicBool,
        log: &mut String,
    ) -> Result<Loaded, Error> {
        self.client.reload_roots();
        memory(log, "start");
        let start = ticks();
        let result = self.load_inner(job, cancel, log, start);
        let _ = writeln!(log, "total_load_ms={}", ticks().wrapping_sub(start));
        memory(log, "after load");
        if let Err(e) = &result {
            let _ = writeln!(log, "load error {e}");
        }
        result
    }

    fn load_inner(
        &mut self,
        job: Job,
        cancel: &AtomicBool,
        log: &mut String,
        start: u32,
    ) -> Result<Loaded, Error> {
        if let Location::Web(url) = &job.location {
            let _ = writeln!(
                log,
                "Navigation {}://{}{}",
                url.scheme(),
                url.authority(),
                url.path()
            );
        } else {
            let _ = writeln!(log, "Navigation local HTML");
        }
        let (location, source, base, status) = match &job.location {
            Location::Home => {
                let file = self.dir.join("home.html");
                let bytes = match read_file(&file, HTML_WIRE) {
                    Ok(bytes) => bytes,
                    Err(Error::Io(_, e)) if e.kind() == wince::io::ErrorKind::NotFound => {
                        include_bytes!("../fixtures/home.html").to_vec()
                    }
                    Err(error) => return Err(error),
                };
                (
                    Location::Home,
                    html::decode(&bytes, None).into_owned(),
                    None,
                    "Local start page".into(),
                )
            }
            Location::Local(file) => {
                let bytes = read_file(file, HTML_WIRE)?;
                (
                    job.location.clone(),
                    html::decode(&bytes, None).into_owned(),
                    None,
                    "Local HTML".into(),
                )
            }
            Location::Web(url) => {
                let (response, bytes) = download(
                    &mut self.client,
                    Request {
                        url: url.clone(),
                        method: job.method,
                        body: &job.body,
                        limit: HTML_WIRE,
                        require_https: job.require_https,
                        allow_cookies: true,
                    },
                    cancel,
                    log,
                )?;
                let status = if let Some(tls) = response.tls {
                    format!(
                        "HTTP {} • TLS 1.{} • verified • {}",
                        response.head.status,
                        tls.protocol.saturating_sub(10),
                        tls.cipher_name()
                    )
                } else {
                    format!("HTTP {}", response.head.status)
                };
                let charset = response.head.charset();
                let text = html::decode(&bytes, charset);
                let media = response.head.media_type();
                let source = if media.is_some_and(|v| v.eq_ignore_ascii_case("text/plain")) {
                    format!("<title>Plain text</title><pre>{}</pre>", escape(&text))
                } else if media.is_none_or(|v| {
                    v.eq_ignore_ascii_case("text/html")
                        || v.eq_ignore_ascii_case("application/xhtml+xml")
                }) {
                    text.into_owned()
                } else {
                    return Err(Error::Invalid(
                        "top-level media type; expected HTML or plain text",
                    ));
                };
                (
                    Location::Web(response.url.clone()),
                    source,
                    Some(response.url),
                    status,
                )
            }
        };
        check(cancel)?;
        let phase = ticks();
        let document =
            Document::parse(&source).map_err(|_| Error::Limit("HTML size, depth or node count"))?;
        let _ = writeln!(
            log,
            "HTML parse_ms={} nodes={}",
            ticks().wrapping_sub(phase),
            document.nodes.len()
        );
        let base = base.map(|url| {
            document
                .nodes
                .iter()
                .find(|n| n.tag() == "base" && n.attr("href").is_some())
                .and_then(|n| url.resolve(n.attr("href")?).ok())
                .filter(|b| !url.secure() || b.secure())
                .unwrap_or(url)
        });
        let secure = matches!(&location,Location::Web(url) if url.secure());
        let mut css = Sheet::default();
        let mut css_ms = 0;
        let mut images = Vec::new();
        let mut cache: Vec<(Url, Arc<Bitmap>)> = Vec::new();
        let mut cache_bytes = 0;
        let mut targets = 0;
        let mut css_bytes = 0;
        for (id, n) in document.nodes.iter().enumerate() {
            check(cancel)?;
            if n.tag() == "style"
                && n.attr("media")
                    .is_none_or(|m| matches!(m.trim(), "all" | "screen" | ""))
            {
                let time = ticks();
                let raw = document.text(id);
                css_bytes += raw.len();
                if css_bytes <= CSS_WIRE {
                    css.append(&raw);
                }
                css_ms += ticks().wrapping_sub(time);
                continue;
            }
            if targets == SUBRESOURCE_MAX || ticks().wrapping_sub(start) >= PAGE_MS {
                continue;
            }
            let stylesheet = n.tag() == "link"
                && n.attr("rel").is_some_and(|r| {
                    r.split_ascii_whitespace()
                        .any(|v| v.eq_ignore_ascii_case("stylesheet"))
                })
                && n.attr("media")
                    .is_none_or(|m| matches!(m.trim(), "all" | "screen" | ""));
            let reference = if stylesheet {
                n.attr("href")
            } else if n.tag() == "img" {
                n.attr("src")
            } else {
                None
            };
            let Some(url) = reference.and_then(|r| base.as_ref()?.resolve(r).ok()) else {
                continue;
            };
            if secure && !url.secure() {
                continue;
            }
            if !stylesheet {
                if let Some((_, img)) = cache.iter().find(|(u, _)| u == &url) {
                    images.push((id, img.clone()));
                    continue;
                }
                if cache_bytes >= CACHE_BYTES {
                    continue;
                }
            }
            targets += 1;
            let limit = if stylesheet { CSS_WIRE } else { IMAGE_WIRE };
            let request = Request {
                url: url.clone(),
                method: Method::Get,
                body: &[],
                limit,
                require_https: secure,
                allow_cookies: matches!(&location, Location::Web(document_url) if document_url.same_origin(&url)),
            };
            match download(&mut self.client, request, cancel, log) {
                Ok((received, bytes)) if received.head.status == 200 => {
                    let phase = ticks();
                    if stylesheet {
                        if received
                            .head
                            .media_type()
                            .is_some_and(|m| m.eq_ignore_ascii_case("text/css"))
                        {
                            let text = html::decode(&bytes, received.head.charset());
                            css_bytes += text.len();
                            if css_bytes <= CSS_WIRE {
                                css.append(&text);
                            }
                        }
                        css_ms += ticks().wrapping_sub(phase);
                    } else if let Ok(img) = image::decode(&bytes) {
                        if cache_bytes + img.rgba.len() <= CACHE_BYTES {
                            let img = Arc::new(Bitmap::new(img));
                            cache_bytes += img.bgrx.len();
                            cache.push((url, img.clone()));
                            images.push((id, img));
                        }
                    } else {
                        let _ = writeln!(log, "image unsupported or malformed");
                    }
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    let _ = writeln!(log, "resource error {e}");
                }
                _ => {}
            }
        }
        let _ = writeln!(
            log,
            "CSS parse_ms={css_ms} bytes={css_bytes}; images={} cache_bytes={cache_bytes}",
            images.len()
        );
        Ok(Loaded {
            location,
            source,
            document,
            css,
            images,
            base,
            status,
        })
    }
}

fn download(
    client: &mut Client,
    request: Request<'_>,
    cancel: &AtomicBool,
    log: &mut String,
) -> Result<(Received, Vec<u8>), Error> {
    let limit = request.limit;
    let mut body = Vec::new();
    let received = client.transfer(request, cancel, log, |_, part| {
        body.extend_from_slice(part);
        Ok(())
    })?;
    check(cancel)?;
    let mut encoding = received.head.headers("content-encoding");
    let first = encoding.next();
    if encoding.next().is_some() {
        return Err(Error::Invalid("multiple content encodings"));
    }
    let body = image::content(body, first, limit)
        .map_err(|_| Error::Invalid("invalid or oversized content encoding"))?;
    drop(encoding);
    Ok((received, body))
}

pub fn escape(text: &str) -> String {
    let mut s = String::new();
    for c in text.chars() {
        match c {
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '&' => s.push_str("&amp;"),
            _ => s.push(c),
        }
    }
    s
}

#[repr(C)]
struct MemoryStatus {
    length: u32,
    load: u32,
    total_phys: u32,
    avail_phys: u32,
    total_page: u32,
    avail_page: u32,
    total_virtual: u32,
    avail_virtual: u32,
}
const _: () = assert!(
    core::mem::size_of::<MemoryStatus>() == 32 && core::mem::align_of::<MemoryStatus>() == 4
);
unsafe extern "system" {
    fn GlobalMemoryStatus(status: *mut MemoryStatus);
}

pub fn memory(log: &mut String, stage: &str) {
    // SAFETY: this CE structure contains only integer fields. It is fully
    // initialized and advertises the exact writable length of the buffer.
    let mut mem: MemoryStatus = unsafe { core::mem::zeroed() };
    mem.length = core::mem::size_of::<MemoryStatus>() as u32;
    unsafe {
        GlobalMemoryStatus(&mut mem);
    }
    let _ = writeln!(
        log,
        "memory {stage}: physical_available={} virtual_available={} physical_total={}",
        mem.avail_phys, mem.avail_virtual, mem.total_phys
    );
}
