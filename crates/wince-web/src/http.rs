//! HTTP framing, request serialization and a bounded session cookie jar.
//! Reads are incremental. Transport deadlines and cancellation belong to the
//! reader. This client uses one response per connection.
use crate::url::Url;
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

const HEADER_LIMIT: usize = 32 * 1024;
const LINE_LIMIT: usize = 8192;
const CHUNK_LIMIT: usize = 16384;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Method {
    Get,
    Head,
    Post,
}

impl Method {
    pub fn redirected(self, status: u16) -> Self {
        match (self, status) {
            (Self::Post, 301 | 302 | 303) => Self::Get,
            _ => self,
        }
    }
}

pub fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

pub fn request(url: &Url, method: Method, cookies: Option<&CookieJar>, data: &[u8]) -> Vec<u8> {
    let verb = match method {
        Method::Get => "GET",
        Method::Head => "HEAD",
        Method::Post => "POST",
    };
    let mut text = format!(
        "{verb} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: WinCEBrowser/0.1\r\nAccept: */*\r\nAccept-Encoding: gzip, deflate\r\nConnection: close\r\n",
        url.target(),
        url.authority()
    );
    if let Some(cookie) = cookies
        .map(|jar| jar.header(url))
        .filter(|value| !value.is_empty())
    {
        let _ = write!(text, "Cookie: {cookie}\r\n");
    }
    if method == Method::Post {
        let _ = write!(
            text,
            "Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n",
            data.len()
        );
    }
    text.push_str("\r\n");
    let mut bytes = text.into_bytes();
    if method == Method::Post {
        bytes.extend_from_slice(data);
    }
    bytes
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Input(E),
    Invalid,
    Truncated,
    Limit,
    Unsupported,
}

#[derive(Debug)]
pub struct Head {
    pub status: u16,
    headers: Vec<(String, String)>,
    framing: Framing,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn headers<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers
            .iter()
            .filter(move |(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn media_type(&self) -> Option<&str> {
        self.header("content-type")
            .map(|v| v.split(';').next().unwrap_or(v).trim())
    }
    pub fn charset(&self) -> Option<&str> {
        self.header("content-type")?
            .split(';')
            .skip(1)
            .find_map(|parameter| {
                let (n, v) = parameter.trim().split_once('=')?;
                n.trim()
                    .eq_ignore_ascii_case("charset")
                    .then(|| v.trim().trim_matches(['"', '\'']))
            })
    }
}

#[derive(Clone, Copy, Debug)]
enum Framing {
    Empty,
    Length(usize),
    Chunked,
    Close,
}

pub struct Response<R> {
    read: R,
    buffer: [u8; 4096],
    start: usize,
    end: usize,
}

fn token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^`_|~".contains(&b)
}

fn header_parts(line: &[u8]) -> Option<(&str, String)> {
    let colon = line.iter().position(|&b| b == b':')?;
    let (name, value) = (&line[..colon], &line[colon + 1..]);
    if name.is_empty()
        || !name.iter().copied().all(token)
        || value.iter().any(|b| (*b < 32 && *b != b'\t') || *b == 127)
    {
        return None;
    }
    let value = match core::str::from_utf8(value) {
        Ok(v) => v.trim_matches([' ', '\t']).to_string(),
        Err(_) => value
            .iter()
            .copied()
            .map(char::from)
            .collect::<String>()
            .trim_matches([' ', '\t'])
            .to_string(),
    };
    Some((core::str::from_utf8(name).ok()?, value))
}

impl<R, E> Response<R>
where
    R: FnMut(&mut [u8]) -> Result<usize, E>,
{
    pub fn new(read: R) -> Self {
        Self {
            read,
            buffer: [0; 4096],
            start: 0,
            end: 0,
        }
    }

    fn fill(&mut self) -> Result<bool, Error<E>> {
        if self.start < self.end {
            return Ok(true);
        }
        self.start = 0;
        self.end = (self.read)(&mut self.buffer).map_err(Error::Input)?;
        if self.end > self.buffer.len() {
            return Err(Error::Invalid);
        }
        Ok(self.end != 0)
    }

    fn byte(&mut self) -> Result<u8, Error<E>> {
        if !self.fill()? {
            return Err(Error::Truncated);
        }
        let byte = self.buffer[self.start];
        self.start += 1;
        Ok(byte)
    }

    fn line(&mut self, budget: &mut usize) -> Result<Vec<u8>, Error<E>> {
        let mut bytes = Vec::new();
        loop {
            let byte = self.byte()?;
            *budget = budget.checked_sub(1).ok_or(Error::Limit)?;
            if byte == b'\n' {
                if bytes.pop() != Some(b'\r') {
                    return Err(Error::Invalid);
                }
                return Ok(bytes);
            }
            if bytes.len() == LINE_LIMIT {
                return Err(Error::Limit);
            }
            bytes.push(byte);
        }
    }

    pub fn read_head(&mut self, method: Method) -> Result<Head, Error<E>> {
        let mut budget = HEADER_LIMIT;
        for _ in 0..8 {
            let line = self.line(&mut budget)?;
            let text = core::str::from_utf8(&line).map_err(|_| Error::Invalid)?;
            let (version, rest) = text.split_once(' ').ok_or(Error::Invalid)?;
            let code = rest.split(' ').next().ok_or(Error::Invalid)?;
            if !matches!(version, "HTTP/1.0" | "HTTP/1.1")
                || code.len() != 3
                || !code.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(Error::Invalid);
            }
            let status = code.parse::<u16>().map_err(|_| Error::Invalid)?;
            let mut headers = Vec::new();
            let mut length = None;
            let mut chunked = false;
            loop {
                let line = self.line(&mut budget)?;
                if line.is_empty() {
                    break;
                }
                let (name, value) = header_parts(&line).ok_or(Error::Invalid)?;
                if name.eq_ignore_ascii_case("content-length") {
                    if value.is_empty()
                        || !value.bytes().all(|b| b.is_ascii_digit())
                        || length
                            .replace(value.parse().map_err(|_| Error::Invalid)?)
                            .is_some()
                    {
                        return Err(Error::Invalid);
                    }
                }
                if name.eq_ignore_ascii_case("transfer-encoding") {
                    if chunked || !value.eq_ignore_ascii_case("chunked") {
                        return Err(Error::Unsupported);
                    }
                    chunked = true;
                }
                if headers.len() == 128 {
                    return Err(Error::Limit);
                }
                headers.push((name.to_ascii_lowercase(), value));
            }
            if !(100..600).contains(&status) || status == 101 || (chunked && length.is_some()) {
                return Err(Error::Invalid);
            }
            if status < 200 {
                continue;
            }
            let framing = if method == Method::Head || matches!(status, 204 | 205 | 304) {
                Framing::Empty
            } else if chunked {
                Framing::Chunked
            } else if let Some(n) = length {
                Framing::Length(n)
            } else {
                Framing::Close
            };
            return Ok(Head {
                status,
                headers,
                framing,
            });
        }
        Err(Error::Limit)
    }

    fn copy(
        &mut self,
        mut count: usize,
        sink: &mut impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), Error<E>> {
        while count > 0 {
            if !self.fill()? {
                return Err(Error::Truncated);
            }
            let n = count.min(self.end - self.start);
            sink(&self.buffer[self.start..self.start + n]).map_err(Error::Input)?;
            self.start += n;
            count -= n;
        }
        Ok(())
    }

    /// Deliver dechunked bytes in slices up to 4096 bytes. A sink can reject
    /// further bytes, and completion requires intact HTTP framing.
    pub fn read_body(
        &mut self,
        head: &Head,
        limit: usize,
        mut sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<usize, Error<E>> {
        match head.framing {
            Framing::Empty => Ok(0),
            Framing::Length(n) => {
                if n > limit {
                    return Err(Error::Limit);
                }
                self.copy(n, &mut sink)?;
                Ok(n)
            }
            Framing::Close => {
                let mut total = 0usize;
                while self.fill()? {
                    let n = self.end - self.start;
                    total = total
                        .checked_add(n)
                        .filter(|n| *n <= limit)
                        .ok_or(Error::Limit)?;
                    self.copy(n, &mut sink)?;
                }
                Ok(total)
            }
            Framing::Chunked => {
                let mut total = 0usize;
                let mut overhead = HEADER_LIMIT + CHUNK_LIMIT * 8;
                for _ in 0..CHUNK_LIMIT {
                    let line = self.line(&mut overhead)?;
                    let size = line.split(|&b| b == b';').next().ok_or(Error::Invalid)?;
                    if size.is_empty() || !size.iter().all(u8::is_ascii_hexdigit) {
                        return Err(Error::Invalid);
                    }
                    let n = usize::from_str_radix(
                        core::str::from_utf8(size).map_err(|_| Error::Invalid)?,
                        16,
                    )
                    .map_err(|_| Error::Limit)?;
                    if n == 0 {
                        let mut trailers = HEADER_LIMIT;
                        loop {
                            let line = self.line(&mut trailers)?;
                            if line.is_empty() {
                                return Ok(total);
                            }
                            header_parts(&line).ok_or(Error::Invalid)?;
                        }
                    }
                    total = total
                        .checked_add(n)
                        .filter(|n| *n <= limit)
                        .ok_or(Error::Limit)?;
                    self.copy(n, &mut sink)?;
                    if self.byte()? != b'\r' || self.byte()? != b'\n' {
                        return Err(Error::Invalid);
                    }
                }
                Err(Error::Limit)
            }
        }
    }
}

#[derive(Default)]
pub struct CookieJar(Vec<Cookie>);

struct Cookie {
    name: String,
    value: String,
    host: String,
    path: String,
    secure: bool,
}

impl CookieJar {
    /// Session cookies only. Restrict explicit Domain to the exact origin
    /// host until a public suffix table is available.
    pub fn store(&mut self, url: &Url, line: &str) {
        if line.len() > 1024 {
            return;
        }
        let mut parts = line.split(';');
        let Some((name, value)) = parts.next().and_then(|p| p.trim().split_once('=')) else {
            return;
        };
        let checked = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        if name.is_empty()
            || !name.bytes().all(token)
            || !checked
                .bytes()
                .all(|b| matches!(b, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e))
        {
            return;
        }
        let mut secure = false;
        let mut path = url
            .path()
            .rsplit_once('/')
            .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p });
        let mut delete = false;
        let mut domain = false;
        for attr in parts {
            let (key, val) = attr.trim().split_once('=').unwrap_or((attr.trim(), ""));
            let val = val.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "secure" => secure = true,
                "domain" => {
                    domain = true;
                    if !val.trim_start_matches('.').eq_ignore_ascii_case(url.host()) {
                        return;
                    }
                }
                "path" if val.starts_with('/') => path = val,
                "max-age" => delete = val.parse::<i64>().is_ok_and(|n| n <= 0),
                _ => {}
            }
        }
        if (secure || name.starts_with("__Secure-") || name.starts_with("__Host-")) && !url.secure()
            || (name.starts_with("__Secure-") && !secure)
            || (name.starts_with("__Host-") && (!secure || domain || path != "/"))
        {
            return;
        }
        if !url.secure()
            && self
                .0
                .iter()
                .any(|c| c.secure && c.host == url.host() && c.name == name)
        {
            return;
        }
        self.0
            .retain(|c| c.name != name || c.host != url.host() || c.path != path);
        if !delete {
            if self.0.len() == 32 {
                self.0.remove(0);
            }
            self.0.push(Cookie {
                name: name.into(),
                value: value.into(),
                host: url.host().into(),
                path: path.into(),
                secure,
            });
        }
    }

    pub fn header(&self, url: &Url) -> String {
        let mut matches: Vec<_> = self
            .0
            .iter()
            .filter(|c| {
                c.host == url.host()
                    && (!c.secure || url.secure())
                    && url.path().strip_prefix(&c.path).is_some_and(|tail| {
                        tail.is_empty() || c.path.ends_with('/') || tail.starts_with('/')
                    })
            })
            .collect();
        matches.sort_by_key(|c| core::cmp::Reverse(c.path.len()));
        let mut out = String::new();
        for c in matches {
            if out.len() + c.name.len() + c.value.len() + 3 > 4096 {
                break;
            }
            if !out.is_empty() {
                out.push_str("; ");
            }
            let _ = write!(out, "{}={}", c.name, c.value);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body(data: &[u8], method: Method, limit: usize) -> Result<Vec<u8>, Error<()>> {
        let mut input = data.chunks(3);
        let mut r = Response::new(|buf: &mut [u8]| {
            let chunk = input.next().unwrap_or_default();
            buf[..chunk.len()].copy_from_slice(chunk);
            Ok(chunk.len())
        });
        let head = r.read_head(method)?;
        let mut body = Vec::new();
        r.read_body(&head, limit, |p| {
            body.extend_from_slice(p);
            Ok(())
        })?;
        Ok(body)
    }

    #[test]
    fn fragmented_wire_and_trailers() {
        let wire = b"HTTP/1.1 103 Early Hints\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\n\r\n2;x=y\r\nhi\r\n0\r\nX-End: yes\r\n\r\n";
        assert_eq!(body(wire, Method::Get, 2).unwrap(), b"hi");
        assert_eq!(body(wire, Method::Get, 1), Err(Error::Limit));
        assert_eq!(
            body(&wire[..wire.len() - 2], Method::Get, 2),
            Err(Error::Truncated)
        );
    }

    #[test]
    fn rejects_ambiguous_framing_and_handles_head() {
        let wire = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n";
        assert!(body(wire, Method::Head, 0).unwrap().is_empty());
        assert_eq!(body(wire, Method::Get, 3), Err(Error::Truncated));
        let bad = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nTransfer-Encoding: chunked\r\n\r\n";
        assert_eq!(body(bad, Method::Get, 3), Err(Error::Invalid));
        assert_eq!(Method::Post.redirected(303), Method::Get);
        assert_eq!(Method::Post.redirected(307), Method::Post);
    }

    #[test]
    fn cookies_are_bounded_by_host_path_and_scheme() {
        let mut jar = CookieJar::default();
        let base = Url::parse("https://a.example.org/sub/a").unwrap();
        jar.store(&base, "a=1; Secure");
        jar.store(&base, "b=2; Domain=example.org");
        jar.store(&base, "c=3; Path=/");
        assert_eq!(jar.header(&base), "a=1; c=3");
        assert_eq!(jar.header(&base.resolve("/submarine").unwrap()), "c=3");
        assert_eq!(
            jar.header(&Url::parse("http://a.example.org/sub").unwrap()),
            "c=3"
        );
        assert!(
            jar.header(&base.resolve("//b.example.org/sub").unwrap())
                .is_empty()
        );
        jar.store(&base, "a=; Secure; Max-Age=0");
        assert_eq!(jar.header(&base), "c=3");
    }
}
