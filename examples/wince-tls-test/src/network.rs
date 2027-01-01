use alloc::{format, vec, vec::Vec};
use core::{cell::Cell, mem, time::Duration};
use wince::fs::File;
use wince::io::{Error, ErrorKind, Read, Result, Write};
use wince::net::{SocketAddr, TcpStream, ToSocketAddrs};
use wince::path::Path;
use wince_sys::coredll::GetTickCount;
use wince_sys::env::{GetVersionExW, OSVERSIONINFOW};
use wince_sys::time::{GetSystemTime, SYSTEMTIME};
use wince_sys::winsock::{WSACleanup, WSADATA, WSAStartup};
use wince_tls_client::{Mode, Runtime, Transport, TransportError};

use super::{Network, Report, Stage};

const TCP_MS: u32 = 15_000;
const IO_MS: u32 = 30_000;
const RESPONSE_LIMIT: usize = 1024 * 1024;
const HEADER_LIMIT: usize = 8192;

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

const _: () = assert!(mem::size_of::<MemoryStatus>() == 32);

unsafe extern "system" {
    fn GlobalMemoryStatus(status: *mut MemoryStatus);
}

pub(super) fn platform_snapshot(report: &mut Report, label: &str) -> Result<()> {
    let mut memory: MemoryStatus = unsafe { mem::zeroed() };
    let mut utc: SYSTEMTIME = unsafe { mem::zeroed() };
    memory.length = mem::size_of::<MemoryStatus>() as u32;
    // SAFETY: both CE structures contain only integers and hold their full outputs.
    unsafe {
        GlobalMemoryStatus(&mut memory);
        GetSystemTime(&mut utc);
    }
    if label == "start" {
        let mut os: OSVERSIONINFOW = unsafe { mem::zeroed() };
        os.dwOSVersionInfoSize = mem::size_of::<OSVERSIONINFOW>() as u32;
        // SAFETY: size and initialized buffer match GetVersionExW.
        if unsafe { GetVersionExW(&mut os) } != 0 {
            report.record(format_args!(
                "CE {}.{} build={}",
                os.dwMajorVersion, os.dwMinorVersion, os.dwBuildNumber
            ))?;
        }
    }
    report.record(format_args!(
        "{label} UTC={:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z physical_available={} physical_total={} process_virtual_available={} memory_load={}%",
        utc.wYear, utc.wMonth, utc.wDay, utc.wHour, utc.wMinute, utc.wSecond,
        memory.avail_phys, memory.total_phys, memory.avail_virtual, memory.load
    ))
}

fn ticks() -> u32 {
    // SAFETY: CE returns the wrapping system milliseconds without arguments.
    unsafe { GetTickCount() }
}

struct Winsock;

impl Winsock {
    fn start() -> Result<Self> {
        // SAFETY: all fields admit zero and Winsock receives the full structure.
        let mut data: WSADATA = unsafe { mem::zeroed() };
        let code = unsafe { WSAStartup(2, &mut data) };
        if code != 0 {
            return Err(Error::from_raw_os_error(code));
        }
        let guard = Self;
        if data.wVersion != 2 {
            return Err(ErrorKind::Unsupported.into());
        }
        Ok(guard)
    }
}

impl Drop for Winsock {
    fn drop(&mut self) {
        // SAFETY: pairs with the successful stage-specific WSAStartup.
        unsafe { WSACleanup() };
    }
}

struct Tcp<'a> {
    stream: TcpStream,
    started: &'a Cell<u32>,
}

impl Tcp<'_> {
    fn remaining(&self) -> core::result::Result<Duration, TransportError> {
        let ms = IO_MS.saturating_sub(ticks().wrapping_sub(self.started.get()));
        if ms == 0 {
            return Err(TransportError::Timeout(0));
        }
        Ok(Duration::from_millis(ms as u64))
    }
}

fn transport_error(error: Error) -> TransportError {
    let code = error.raw_os_error().unwrap_or(0) as u32;
    match error.kind() {
        ErrorKind::TimedOut => TransportError::Timeout(code),
        _ => TransportError::Io(code),
    }
}

// SAFETY: the callbacks only access this socket and its deadline, and adhere
// to the synchronous non-reentrant transport contract.
unsafe impl Transport for Tcp<'_> {
    fn send(&mut self, data: &[u8]) -> core::result::Result<usize, TransportError> {
        self.stream
            .set_write_timeout(Some(self.remaining()?))
            .map_err(transport_error)?;
        self.stream.write(data).map_err(transport_error)
    }

    fn recv(&mut self, data: &mut [u8]) -> core::result::Result<usize, TransportError> {
        self.stream
            .set_read_timeout(Some(self.remaining()?))
            .map_err(transport_error)?;
        self.stream.read(data).map_err(transport_error)
    }
}

fn connect(addresses: &[SocketAddr]) -> Result<TcpStream> {
    let started = ticks();
    let mut error = ErrorKind::InvalidInput.into();
    for addr in addresses {
        let remaining = TCP_MS.saturating_sub(ticks().wrapping_sub(started));
        if remaining == 0 {
            return Err(ErrorKind::TimedOut.into());
        }
        match TcpStream::connect_timeout(addr, Duration::from_millis(remaining as u64)) {
            Ok(stream) => return Ok(stream),
            Err(last) => error = last,
        }
    }
    Err(error)
}

fn read_ca(path: &Path) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size == 0 || size > 1024 * 1024 {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; size as usize];
    file.read_exact(&mut data)?;
    if file.read(&mut [0])? != 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(data)
}

pub(super) fn run(
    runtime: &Runtime<'_>,
    dir: &Path,
    config: &Network,
    report: &mut Report,
) -> Result<()> {
    let _winsock = report.step(Stage::Winsock, Winsock::start)?;
    let resolve = config.connect_host.as_deref().unwrap_or(&config.host);
    let addresses: Vec<_> = report.step(Stage::Dns, || {
        let addresses: Vec<_> = (resolve, config.port).to_socket_addrs()?.collect();
        if addresses.is_empty() {
            return Err(Error::from(ErrorKind::NotFound));
        }
        Ok(addresses)
    })?;
    report.record(format_args!(
        "Resolved {resolve} -> {addresses:?}, TLS name={}",
        config.host
    ))?;
    let stream = report.step(Stage::Tcp, || connect(&addresses))?;
    let started = Cell::new(ticks());
    let mut transport = Tcp {
        stream,
        started: &started,
    };
    let ca_path = dir.join(&config.ca_path);
    // Keep configuration failures in the report alongside the handshake stage.
    let mut certificate_error = None;
    let handshake = report.step(Stage::Handshake, || {
        let ca = read_ca(&ca_path).map_err(HandshakeError::File)?;
        let mut context = runtime.create(Mode::Client, config.protocol)?;
        context.load_ca(&ca)?;
        context.set_hostname(&config.host)?;
        let mut session = context.attach(&mut transport)?;
        started.set(ticks());
        session.handshake().inspect_err(|error| {
            if error.status == wince_tls_client::CERTIFICATE_ERROR {
                certificate_error = Some(*error);
            }
        })?;
        Ok::<_, HandshakeError>(session)
    });
    if let Some(error) = certificate_error {
        report.step::<(), _>(Stage::Certificates, || Err(error))?;
    }
    let mut session = handshake?;
    report.record(format_args!(
        "handshake_ms={}",
        ticks().wrapping_sub(started.get())
    ))?;
    let info = report.step(Stage::Certificates, || {
        let info = session.info().map_err(HandshakeError::Tls)?;
        if !info.peer_verified() {
            return Err(HandshakeError::Unverified);
        }
        Ok(info)
    })?;
    report.record(format_args!(
        "TLS 1.{} cipher={} (0x{:04x}) verified={} flags=0x{:08x}",
        info.protocol - 10,
        info.cipher_name(),
        info.cipher_suite,
        info.peer_verified(),
        info.verify_flags
    ))?;
    platform_snapshot(report, "after handshake")?;
    report.record(format_args!(
        "TLS heap after handshake {:?}",
        runtime.memory_usage()
    ))?;

    let host = if config.port == 443 {
        config.host.clone()
    } else {
        format!("{}:{}", config.host, config.port)
    };
    let request = format!(
        "GET {} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n",
        config.path
    );
    report.step(Stage::Get, || {
        started.set(ticks());
        let mut bytes = request.as_bytes();
        while !bytes.is_empty() {
            let count = session.write(bytes)?;
            bytes = &bytes[count..];
        }
        Ok::<_, wince_tls_client::Error>(())
    })?;

    let response = report.step(Stage::Response, || {
        started.set(ticks());
        let mut response = HttpResponse::default();
        let mut buffer = [0; 2048];
        loop {
            let n = session.read(&mut buffer).map_err(HandshakeError::Tls)?;
            if n == 0 {
                break;
            }
            response.push(&buffer[..n]).map_err(HandshakeError::Http)?;
        }
        response.finish().map_err(HandshakeError::Http)
    });
    let close = report.step(Stage::Close, || {
        started.set(ticks());
        session.close_notify()
    });
    let (status, received) = response?;
    report.record(format_args!(
        "HTTP status={status} total_plaintext_bytes={received}"
    ))?;
    close
}

enum HandshakeError {
    File(Error),
    Tls(wince_tls_client::Error),
    Unverified,
    Http(&'static str),
}

impl core::fmt::Debug for HandshakeError {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::File(error) => write!(out, "CA file {error:?}"),
            Self::Tls(error) => error.fmt(out),
            Self::Unverified => out.write_str("peer verification incomplete"),
            Self::Http(error) => out.write_str(error),
        }
    }
}

impl From<wince_tls_client::Error> for HandshakeError {
    fn from(error: wince_tls_client::Error) -> Self {
        Self::Tls(error)
    }
}

#[derive(Default)]
struct HttpResponse {
    header: Vec<u8>,
    end: Option<usize>,
    total: usize,
}

impl HttpResponse {
    fn push(&mut self, bytes: &[u8]) -> core::result::Result<(), &'static str> {
        self.total += bytes.len();
        if self.total > RESPONSE_LIMIT {
            return Err("HTTP response exceeded 1 MiB");
        }
        if self.end.is_none() {
            for &byte in bytes {
                if self.header.len() == HEADER_LIMIT {
                    return Err("HTTP headers exceeded 8 KiB");
                }
                self.header.push(byte);
                if self.header.ends_with(b"\r\n\r\n") {
                    self.end = Some(self.header.len());
                    break;
                }
            }
        }
        Ok(())
    }

    fn finish(self) -> core::result::Result<(u16, usize), &'static str> {
        let end = self.end.ok_or("incomplete HTTP headers")?;
        let header = core::str::from_utf8(&self.header).map_err(|_| "non-UTF-8 HTTP headers")?;
        let mut lines = header.split("\r\n");
        let (version, rest) = lines
            .next()
            .and_then(|line| line.split_once(' '))
            .ok_or("missing HTTP status line")?;
        let code = rest.split(' ').next().ok_or("missing HTTP status code")?;
        if !matches!(version, "HTTP/1.0" | "HTTP/1.1")
            || code.len() != 3
            || !code.bytes().all(|b| b.is_ascii_digit())
        {
            return Err("invalid HTTP status line");
        }
        let status: u16 = code.parse().map_err(|_| "invalid HTTP status code")?;
        if !(200..600).contains(&status) {
            return Err("expected final HTTP status");
        }
        let mut length = None;
        for line in lines.take_while(|line| !line.is_empty()) {
            let (name, value) = line.split_once(':').ok_or("invalid HTTP header")?;
            if name.eq_ignore_ascii_case("transfer-encoding") {
                return Err("transfer encoding is unsupported in this HTTP/1.0 probe");
            }
            if name.eq_ignore_ascii_case("content-length") {
                let n = value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| "invalid Content-Length")?;
                if length.replace(n).is_some() {
                    return Err("duplicate Content-Length");
                }
            }
        }
        let body = self.total - end;
        let bodyless = matches!(status, 204 | 304);
        if (bodyless && body != 0) || (!bodyless && length.is_some_and(|n| n != body)) {
            return Err("HTTP response body length disagrees with headers");
        }
        Ok((status, self.total))
    }
}

#[cfg(test)]
mod tests {
    use super::HttpResponse;

    #[test]
    fn bounded_http_response() {
        let mut response = HttpResponse::default();
        response.push(b"HTTP/1.0 200 OK\r\nContent-Len").unwrap();
        response.push(b"gth: 2\r\n\r\nok").unwrap();
        assert_eq!(response.finish().unwrap().0, 200);

        let mut short = HttpResponse::default();
        short
            .push(b"HTTP/1.0 200 OK\r\nContent-Length: 3\r\n\r\nok")
            .unwrap();
        assert!(short.finish().is_err());

        let mut huge = HttpResponse::default();
        assert!(huge.push(&[b'x'; 8193]).is_err());
    }
}
