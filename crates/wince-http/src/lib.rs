//! Synchronous CE HTTP/HTTPS client. Use an application worker for DNS and
//! I/O. Response callbacks receive dechunked bytes before content decoding.
#![no_std]
extern crate alloc;

use alloc::{string::String, vec::Vec};
use core::{
    cell::Cell,
    fmt::{self, Write},
    net::Ipv4Addr,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use wince::{
    fs::File,
    io::{self, Read, Write as IoWrite},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
};
use wince_sys::coredll::GetTickCount;
use wince_tls_client::{
    ConnectionInfo, INSTALLED_CA, Mode, Module, Protocol, Transport, TransportError,
};
use wince_web::http::{self, Response};
pub use wince_web::{
    http::{CookieJar, Head, Method},
    url::Url,
};

const IO_MS: u32 = 25_000;
const CONNECT_MS: u32 = 12_000;
const CHECK_MS: u32 = 180;
const MAX_CA: usize = 1024 * 1024;
const MAX_REDIRECTS: usize = 8;
static TLS_IN_USE: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub enum Error {
    Cancelled,
    TimedOut,
    Io(&'static str, io::Error),
    Loader(wince_tls_client::LoadError),
    RuntimeCa(io::Error),
    Tls(&'static str, wince_tls_client::Error),
    Invalid(&'static str),
    Limit(&'static str),
    TlsBusy,
    Unverified,
}

pub struct Received {
    pub url: Url,
    pub head: Head,
    pub tls: Option<ConnectionInfo>,
    pub bytes: usize,
}

pub struct Request<'a> {
    pub url: Url,
    pub method: Method,
    pub body: &'a [u8],
    pub limit: usize,
    /// Prevent redirect downgrade for HTTPS-originated resource loads.
    pub require_https: bool,
    /// Allow session cookies for this request and same-origin redirects.
    pub allow_cookies: bool,
}

pub struct Client {
    portable_dll: Option<PathBuf>,
    ca_file: PathBuf,
    ca: Option<Vec<u8>>,
    pub cookies: CookieJar,
    /// Optional explicit DNS route override for a named test fixture. It
    /// leaves the HTTP authority, TLS SNI and verification name intact.
    pub route: Option<(String, Ipv4Addr)>,
}

fn log_runtime(module: &Module, log: &mut impl Write) -> Result<(), Error> {
    let abi = wince_tls_client::ABI_VERSION;
    match module.runtime_version().map_err(Error::Loader)? {
        Some(version) => {
            let _ = writeln!(log, "WinCE Runtime {version}; TLS ABI {abi}");
        }
        None => {
            let _ = writeln!(log, "WinCE Runtime version unavailable; TLS ABI {abi}");
        }
    }
    Ok(())
}

pub fn ticks() -> u32 {
    // SAFETY: this CE clock takes no pointers and returns wrapping milliseconds.
    unsafe { GetTickCount() }
}

pub fn read_file(path: &Path, max: usize) -> Result<Vec<u8>, Error> {
    let mut file = File::open(path).map_err(|e| Error::Io("open file", e))?;
    let size = file
        .metadata()
        .map_err(|e| Error::Io("file length", e))?
        .len();
    if size > max as u64 {
        return Err(Error::Limit("file size"));
    }
    let mut out = alloc::vec![0; size as usize];
    file.read_exact(&mut out)
        .map_err(|e| Error::Io("read file", e))?;
    if file
        .read(&mut [0])
        .map_err(|e| Error::Io("read file tail", e))?
        != 0
    {
        return Err(Error::Limit("file size changed"));
    }
    Ok(out)
}

impl Client {
    /// Use the TLS DLL and trust bundle from the separately installed Runtime CAB.
    pub fn installed() -> Self {
        Self {
            portable_dll: None,
            ca_file: PathBuf::from(INSTALLED_CA),
            ca: None,
            cookies: CookieJar::default(),
            route: None,
        }
    }

    fn open_tls(&self, log: &mut impl Write) -> Result<Module, Error> {
        let module = match &self.portable_dll {
            // SAFETY: the portable constructor requires a trusted absolute path.
            Some(path) => unsafe { Module::open(path) },
            None => Module::open_installed(),
        }
        .map_err(Error::Loader)?;
        let _ = writeln!(log, "DLL loaded from {}", module.path());
        Ok(module)
    }

    fn load_roots(&mut self) -> Result<(), Error> {
        if self.ca.is_none() {
            let ca = read_file(&self.ca_file, MAX_CA).map_err(|error| match error {
                Error::Io(_, error) if self.portable_dll.is_none() => Error::RuntimeCa(error),
                error => error,
            })?;
            let first = ca
                .windows(27)
                .position(|s| s == b"-----BEGIN CERTIFICATE-----")
                .ok_or(Error::Invalid("CA bundle must contain PEM certificates"))?;
            self.ca = Some(ca[first..].to_vec());
        }
        Ok(())
    }

    /// Check installation and record the actual loaded DLL, version and ABI.
    pub fn check_runtime(&mut self, log: &mut impl Write) -> Result<(), Error> {
        let module = self.open_tls(log)?;
        let exports = module.resolve().map_err(Error::Loader)?;
        exports.check_abi().map_err(Error::Loader)?;
        log_runtime(&module, log)?;
        self.load_roots()
    }

    /// # Safety
    /// The absolute companion DLL path and its directory must be protected
    /// from untrusted modification. The CA file is part of the trust policy.
    pub unsafe fn new(dll: PathBuf, ca_file: PathBuf) -> Self {
        Self {
            portable_dll: Some(dll),
            ca_file,
            ca: None,
            cookies: CookieJar::default(),
            route: None,
        }
    }

    /// The next HTTPS request reloads the locally managed trust bundle.
    pub fn reload_roots(&mut self) {
        self.ca = None;
    }

    /// Transfer the final response incrementally. Cancel is sampled before
    /// each operation and between short I/O waits. An executing CE resolver
    /// call or connect attempt can take longer to return.
    pub fn transfer(
        &mut self,
        mut request: Request<'_>,
        cancel: &AtomicBool,
        log: &mut impl Write,
        mut data: impl FnMut(&Head, &[u8]) -> Result<(), Error>,
    ) -> Result<Received, Error> {
        if request.body.len() > 64 * 1024 {
            return Err(Error::Limit("request body"));
        }
        let start = ticks();
        for index in 0..=MAX_REDIRECTS {
            check(cancel)?;
            if request.require_https && !request.url.secure() {
                return Err(Error::Invalid("mixed content or HTTPS downgrade"));
            }
            let wire = http::request(
                &request.url,
                request.method,
                request.allow_cookies.then_some(&self.cookies),
                request.body,
            );
            let (head, bytes, tls) = if request.url.secure() {
                // Keep initialization, the DLL reference and its session on this thread.
                let _guard = RuntimeGuard::lock()?;
                let module = self.open_tls(log)?;
                let exports = module.resolve().map_err(Error::Loader)?;
                let checked = exports.check_abi().map_err(Error::Loader)?;
                log_runtime(&module, log)?;
                self.load_roots()?;
                let mut socket = self.connect(&request.url, cancel, log)?;
                let runtime = checked
                    .initialize()
                    .map_err(|e| Error::Tls("initialize", e))?;
                let mut context = runtime
                    .create(Mode::Client, Protocol::Both)
                    .map_err(|e| Error::Tls("create", e))?;
                context
                    .load_ca(self.ca.as_deref().ok_or(Error::Invalid("missing CA"))?)
                    .map_err(|e| Error::Tls("load CA", e))?;
                context
                    .set_hostname(request.url.host())
                    .map_err(|e| Error::Tls("TLS SNI/hostname", e))?;
                let phase = ticks();
                let deadline = &socket.deadline;
                let mut transport = TlsSocket {
                    stream: &mut socket.stream,
                    deadline,
                    cancel,
                };
                let mut session = context
                    .attach(&mut transport)
                    .map_err(|e| Error::Tls("attach", e))?;
                session
                    .handshake()
                    .map_err(|e| tls_error(cancel, "handshake", e))?;
                let info = session
                    .info()
                    .map_err(|e| Error::Tls("connection info", e))?;
                if !info.peer_verified() {
                    return Err(Error::Unverified);
                }
                let _ = writeln!(
                    log,
                    "TLS handshake_ms={} version={} cipher={} verified={} flags={}",
                    ticks().wrapping_sub(phase),
                    info.protocol,
                    info.cipher_name(),
                    info.peer_verified(),
                    info.verify_flags
                );
                deadline.set(ticks());
                send_all(&wire, |b| {
                    session.write(b).map_err(|e| tls_error(cancel, "write", e))
                })?;
                let result = read_response(
                    request.method,
                    request.limit,
                    |b| session.read(b).map_err(|e| tls_error(cancel, "read", e)),
                    &mut data,
                )?;
                // HTTP framing proves completeness for length/chunked. A close-delimited
                // TLS response requires the peer alert through Session::read.
                deadline.set(ticks().wrapping_sub(IO_MS - 300));
                if let Err(e) = session.close_notify() {
                    let _ = writeln!(log, "TLS close alert: {e:?}");
                }
                drop(session);
                let _ = writeln!(log, "TLS heap after request {:?}", runtime.memory_usage());
                (result.0, result.1, Some(info))
            } else {
                let mut socket = self.connect(&request.url, cancel, log)?;
                send_all(&wire, |b| socket.write(b))?;
                let (head, bytes) =
                    read_response(request.method, request.limit, |b| socket.read(b), &mut data)?;
                (head, bytes, None)
            };
            let _ = writeln!(
                log,
                "HTTP status={} body_bytes={} elapsed_ms={}",
                head.status,
                bytes,
                ticks().wrapping_sub(start)
            );
            if request.allow_cookies {
                for value in head.headers("set-cookie") {
                    self.cookies.store(&request.url, value);
                }
            }
            if http::is_redirect(head.status) {
                if let Some(location) = head.header("location") {
                    if index == MAX_REDIRECTS {
                        return Err(Error::Limit("redirect count"));
                    }
                    let next = request
                        .url
                        .resolve(location)
                        .map_err(|_| Error::Invalid("redirect location"))?;
                    request.method = request.method.redirected(head.status);
                    if request.method == Method::Post && !next.same_origin(&request.url) {
                        return Err(Error::Invalid("cross-origin POST redirect"));
                    }
                    request.allow_cookies &= next.same_origin(&request.url);
                    request.url = next;
                    continue;
                }
            }
            return Ok(Received {
                url: request.url,
                head,
                tls,
                bytes,
            });
        }
        Err(Error::Limit("redirect count"))
    }

    fn connect<'a>(
        &self,
        url: &Url,
        cancel: &'a AtomicBool,
        log: &mut impl Write,
    ) -> Result<Socket<'a>, Error> {
        let start = ticks();
        let endpoints = match &self.route {
            Some((name, ip)) if name == url.host() => alloc::vec![(*ip, url.port()).into()],
            _ => (url.host(), url.port())
                .to_socket_addrs()
                .map_err(|e| Error::Io("DNS", e))?
                .take(8)
                .collect(),
        };
        let _ = writeln!(
            log,
            "DNS {} addresses={endpoints:?} ms={}",
            url.host(),
            ticks().wrapping_sub(start)
        );
        let start = ticks();
        let mut last = Error::Invalid("DNS returned no addresses");
        for endpoint in endpoints {
            check(cancel)?;
            let ms = CONNECT_MS.saturating_sub(ticks().wrapping_sub(start));
            if ms == 0 {
                return Err(Error::TimedOut);
            }
            match TcpStream::connect_timeout(&endpoint, Duration::from_millis(ms.min(5000).into()))
            {
                Ok(stream) => {
                    let _ = writeln!(
                        log,
                        "TCP {endpoint} connected ms={}",
                        ticks().wrapping_sub(start)
                    );
                    return Ok(Socket {
                        stream,
                        deadline: Cell::new(ticks()),
                        cancel,
                    });
                }
                Err(error) => last = Error::Io("TCP connect", error),
            }
        }
        Err(last)
    }
}

fn read_response(
    method: Method,
    limit: usize,
    read: impl FnMut(&mut [u8]) -> Result<usize, Error>,
    data: &mut impl FnMut(&Head, &[u8]) -> Result<(), Error>,
) -> Result<(Head, usize), Error> {
    let mut response = Response::new(read);
    let head = response.read_head(method).map_err(framing)?;
    if http::is_redirect(head.status) && head.header("location").is_some() {
        return Ok((head, 0));
    }
    data(&head, &[])?;
    let bytes = response
        .read_body(&head, limit, |part| data(&head, part))
        .map_err(framing)?;
    Ok((head, bytes))
}

fn framing(e: http::Error<Error>) -> Error {
    match e {
        http::Error::Input(e) => e,
        http::Error::Invalid => Error::Invalid("HTTP framing"),
        http::Error::Truncated => Error::Invalid("truncated HTTP response"),
        http::Error::Limit => Error::Limit("HTTP framing/body"),
        http::Error::Unsupported => Error::Invalid("unsupported transfer encoding"),
    }
}

fn send_all(
    mut bytes: &[u8],
    mut send: impl FnMut(&[u8]) -> Result<usize, Error>,
) -> Result<(), Error> {
    while !bytes.is_empty() {
        let n = send(bytes)?;
        if n == 0 || n > bytes.len() {
            return Err(Error::Invalid("short socket write"));
        }
        bytes = &bytes[n..];
    }
    Ok(())
}

pub fn check(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Acquire) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

struct RuntimeGuard;
impl RuntimeGuard {
    fn lock() -> Result<Self, Error> {
        TLS_IN_USE
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| Error::TlsBusy)?;
        Ok(Self)
    }
}
impl Drop for RuntimeGuard {
    fn drop(&mut self) {
        TLS_IN_USE.store(false, Ordering::Release);
    }
}

struct Socket<'a> {
    stream: TcpStream,
    deadline: Cell<u32>,
    cancel: &'a AtomicBool,
}

fn io_wait(
    cancel: &AtomicBool,
    deadline: &Cell<u32>,
    mut attempt: impl FnMut(Duration) -> io::Result<usize>,
) -> Result<usize, Error> {
    loop {
        check(cancel)?;
        let ms = IO_MS.saturating_sub(ticks().wrapping_sub(deadline.get()));
        if ms == 0 {
            return Err(Error::TimedOut);
        }
        match attempt(Duration::from_millis(ms.min(CHECK_MS).into())) {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
            Err(e) => return Err(Error::Io("TCP I/O", e)),
            Ok(n) => return Ok(n),
        }
    }
}

impl Socket<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> Result<usize, Error> {
        io_wait(self.cancel, &self.deadline, |timeout| {
            self.stream.set_read_timeout(Some(timeout))?;
            self.stream.read(bytes)
        })
    }
    fn write(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        io_wait(self.cancel, &self.deadline, |timeout| {
            self.stream.set_write_timeout(Some(timeout))?;
            self.stream.write(bytes)
        })
    }
}

struct TlsSocket<'a> {
    stream: &'a mut TcpStream,
    deadline: &'a Cell<u32>,
    cancel: &'a AtomicBool,
}

fn transport_error(e: Error) -> TransportError {
    match e {
        Error::TimedOut | Error::Cancelled => TransportError::Timeout(0),
        Error::Io(_, e) => TransportError::Io(e.raw_os_error().unwrap_or(0) as u32),
        _ => TransportError::Io(0),
    }
}
fn tls_error(cancel: &AtomicBool, stage: &'static str, e: wince_tls_client::Error) -> Error {
    if cancel.load(Ordering::Acquire) {
        Error::Cancelled
    } else {
        Error::Tls(stage, e)
    }
}

// SAFETY: callbacks synchronously access one owned stream and one borrowed
// deadline, without retaining any buffers or calling back into the TLS DLL.
unsafe impl Transport for TlsSocket<'_> {
    fn send(&mut self, b: &[u8]) -> Result<usize, TransportError> {
        io_wait(self.cancel, self.deadline, |timeout| {
            self.stream.set_write_timeout(Some(timeout))?;
            self.stream.write(b)
        })
        .map_err(transport_error)
    }
    fn recv(&mut self, b: &mut [u8]) -> Result<usize, TransportError> {
        io_wait(self.cancel, self.deadline, |timeout| {
            self.stream.set_read_timeout(Some(timeout))?;
            self.stream.read(b)
        })
        .map_err(transport_error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(stage, e) => write!(out, "{stage}: {e}"),
            Self::Tls(stage, e) => write!(out, "TLS {stage}: {e:?}"),
            Self::Loader(e) => write!(out, "{e}"),
            Self::RuntimeCa(e) => write!(
                out,
                "Shared CA bundle unavailable ({e}). Reinstall WinCERuntime.cab."
            ),
            Self::Limit(stage) => write!(out, "Limit exceeded: {stage}"),
            Self::Invalid(stage) => write!(out, "Invalid or unsupported: {stage}"),
            Self::Cancelled => out.write_str("Cancelled"),
            Self::TimedOut => out.write_str("Request timed out"),
            Self::Unverified => out.write_str("TLS peer verification failed"),
            Self::TlsBusy => out.write_str("TLS runtime busy"),
        }
    }
}
