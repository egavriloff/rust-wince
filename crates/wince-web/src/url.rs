//! HTTP(S) URLs with ASCII DNS/IPv4 authorities and UTF-8 percent encoding.
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::{self, Write};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Url {
    secure: bool,
    host: String,
    port: u16,
    target: String,
    fragment: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidUrl;

fn encode(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~:/?[]@!$&'()*+,;=%".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn normalize(target: &str) -> String {
    let (path, query) = target
        .split_once('?')
        .map_or((target, None), |(p, q)| (p, Some(q)));
    let mut parts = Vec::new();
    let mut segments = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(part) = segments.next() {
        let dots = if part.len() <= 6 {
            part.to_ascii_lowercase().replace("%2e", ".")
        } else {
            String::new()
        };
        match dots.as_str() {
            "." | ".." => {
                if dots == ".." {
                    parts.pop();
                }
                if segments.peek().is_none() {
                    parts.push("");
                }
            }
            _ => parts.push(part),
        }
    }
    let mut out = "/".to_string();
    out.push_str(&encode(&parts.join("/")));
    if let Some(q) = query {
        out.push('?');
        out.push_str(&encode(q));
    }
    out
}

fn valid(input: &str) -> Result<&str, InvalidUrl> {
    let input = input.trim();
    if input.len() > 4096 || input.chars().any(|c| c.is_control() || c == '\\') {
        return Err(InvalidUrl);
    }
    Ok(input)
}

impl Url {
    pub fn parse(input: &str) -> Result<Self, InvalidUrl> {
        let input = valid(input)?;
        let (scheme, rest) = input.split_once("://").ok_or(InvalidUrl)?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "http" => false,
            "https" => true,
            _ => return Err(InvalidUrl),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..end];
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>().ok().filter(|n| *n > 0).ok_or(InvalidUrl)?,
            ),
            None => (authority, if secure { 443 } else { 80 }),
        };
        let host = host.strip_suffix('.').unwrap_or(host);
        if host.is_empty()
            || host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(InvalidUrl);
        }
        let (target, fragment) = split_fragment(&rest[end..]);
        Ok(Self {
            secure,
            host: host.to_ascii_lowercase(),
            port,
            target: normalize(target),
            fragment,
        })
    }

    pub fn resolve(&self, reference: &str) -> Result<Self, InvalidUrl> {
        let reference = valid(reference)?;
        if reference
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|p| p.contains(':'))
        {
            return Self::parse(reference);
        }
        if reference.starts_with("//") {
            return Self::parse(&format!("{}:{reference}", self.scheme()));
        }
        let (target, fragment) = split_fragment(reference);
        let mut result = self.clone();
        result.fragment = fragment;
        result.target = match target.as_bytes().first() {
            None => self.target.clone(),
            Some(b'/') => normalize(target),
            Some(b'?') => normalize(&format!("{}{target}", self.path())),
            _ => normalize(&format!(
                "{}/{target}",
                self.path().rsplit_once('/').ok_or(InvalidUrl)?.0
            )),
        };
        if result.target.len() > 4096 {
            return Err(InvalidUrl);
        }
        Ok(result)
    }

    pub fn secure(&self) -> bool {
        self.secure
    }
    pub fn scheme(&self) -> &'static str {
        if self.secure { "https" } else { "http" }
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("/")
    }
    pub fn fragment(&self) -> Option<&str> {
        self.fragment.as_deref()
    }
    pub fn authority(&self) -> String {
        if self.port == if self.secure { 443 } else { 80 } {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
    pub fn same_origin(&self, other: &Self) -> bool {
        self.secure == other.secure && self.host == other.host && self.port == other.port
    }
}

fn split_fragment(s: &str) -> (&str, Option<String>) {
    s.split_once('#')
        .map_or((s, None), |(p, f)| (p, Some(encode(f))))
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}{}", self.scheme(), self.authority(), self.target)?;
        if let Some(fragment) = &self.fragment {
            write!(f, "#{fragment}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_and_normalizes() {
        let base = Url::parse("HTTPS://Example.org:8443/a/b?q=/").unwrap();
        assert_eq!(
            base.resolve("../x//y#there").unwrap().to_string(),
            "https://example.org:8443/x//y#there"
        );
        assert_eq!(base.resolve("?q=é").unwrap().target(), "/a/b?q=%C3%A9");
        assert_eq!(base.resolve("/a/%2e%2e/b").unwrap().target(), "/b");
        assert_eq!(base.resolve("#h").unwrap().target(), "/a/b?q=/");
        assert_eq!(base.resolve("//other.org/a").unwrap().host(), "other.org");
    }

    #[test]
    fn refuses_unsafe_authorities_and_schemes() {
        let base = Url::parse("https://example.org").unwrap();
        for bad in [
            "file:///a",
            "https://a@b",
            "https://a:0/",
            "https://a/a\r\nb",
            "\\x",
            "javascript:x",
            "//a..b/",
        ] {
            assert!(base.resolve(bad).is_err(), "{bad}");
        }
    }
}
