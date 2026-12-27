use super::*;
#[cfg(test)]
use crate::net_host::{freeaddrinfo, getaddrinfo};
use alloc::{ffi::CString, string::String, vec, vec::Vec};
use core::ptr;

/// Resolve a numeric address, address list or host and port. Numeric forms
/// require no OS calls. ASCII hostnames use blocking IPv4 Winsock resolution.
/// Use brackets around IPv6 literals in strings containing a port.
pub trait ToSocketAddrs {
    type Iter: Iterator<Item = SocketAddr>;
    fn to_socket_addrs(&self) -> Result<Self::Iter>;
}

macro_rules! numeric {
    ($($ty:ty),+) => {$(
        impl ToSocketAddrs for $ty {
            type Iter = core::option::IntoIter<SocketAddr>;
            fn to_socket_addrs(&self) -> Result<Self::Iter> {
                Ok(Some((*self).into()).into_iter())
            }
        }
    )+};
}

numeric!(
    SocketAddr,
    SocketAddrV4,
    SocketAddrV6,
    (IpAddr, u16),
    (Ipv4Addr, u16),
    (Ipv6Addr, u16),
    ([u8; 4], u16),
    ([u8; 16], u16),
    ([u16; 8], u16)
);

impl<T: ToSocketAddrs + ?Sized> ToSocketAddrs for &T {
    type Iter = T::Iter;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        T::to_socket_addrs(*self)
    }
}

impl<'a> ToSocketAddrs for &'a [SocketAddr] {
    type Iter = core::iter::Cloned<core::slice::Iter<'a, SocketAddr>>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        Ok(self.iter().cloned())
    }
}

impl ToSocketAddrs for str {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        if let Ok(addr) = self.parse::<SocketAddr>() {
            return Ok(vec![addr].into_iter());
        }
        let (host, port) = self.rsplit_once(':').ok_or(ErrorKind::InvalidInput)?;
        if host.contains(':') {
            return Err(ErrorKind::InvalidInput.into());
        }
        (
            host,
            port.parse::<u16>().map_err(|_| ErrorKind::InvalidInput)?,
        )
            .to_socket_addrs()
    }
}

impl ToSocketAddrs for String {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        self.as_str().to_socket_addrs()
    }
}

impl ToSocketAddrs for (String, u16) {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        (self.0.as_str(), self.1).to_socket_addrs()
    }
}

impl ToSocketAddrs for (&str, u16) {
    type Iter = vec::IntoIter<SocketAddr>;
    fn to_socket_addrs(&self) -> Result<Self::Iter> {
        let (host, port) = *self;
        if let Ok(ip) = host.parse::<IpAddr>() {
            return Ok(vec![SocketAddr::new(ip, port)].into_iter());
        }
        if host.is_empty() || !host.is_ascii() || host.contains([':', '[', ']']) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let name = CString::new(host).map_err(|_| ErrorKind::InvalidInput)?;
        let _guard = Winsock::start()?;
        let hints = addrinfo {
            ai_family: AF_INET,
            ..Default::default()
        };
        let mut head = ptr::null_mut();
        // SAFETY: NUL-terminated name and initialized hints live through the
        // call. No service lookup. Only success transfers the result list.
        let code = unsafe { getaddrinfo(name.as_ptr(), ptr::null(), &hints, &mut head) };
        if code != 0 {
            return Err(Error::from_raw_os_error(code));
        }
        if head.is_null() {
            return Err(ErrorKind::InvalidData.into());
        }
        let list = Addresses(head);
        let mut current = list.0;
        let mut addresses = Vec::new();
        // SAFETY: Winsock owns a null-terminated list until list drops.
        while let Some(node) = unsafe { current.as_ref() } {
            current = node.ai_next;
            if node.ai_family != AF_INET {
                continue;
            }
            if node.ai_addr.is_null() || node.ai_addrlen != ADDR_LEN as usize {
                return Err(ErrorKind::InvalidData.into());
            }
            let raw = node.ai_addr.cast::<SOCKADDR_IN>();
            // SAFETY: validated the IPv4 result size. Copy only the family
            // and IP before freeaddrinfo, without relying on alignment or
            // reading reserved bytes or the unused service port.
            let (family, ip) = unsafe {
                (
                    (&raw const (*raw).sin_family).read_unaligned(),
                    (&raw const (*raw).sin_addr).read_unaligned(),
                )
            };
            if family != AF_INET as i16 {
                return Err(ErrorKind::InvalidData.into());
            }
            addresses.push(SocketAddr::from((ip.to_ne_bytes(), port)));
        }
        Ok(addresses.into_iter())
    }
}

struct Addresses(*mut addrinfo);
impl Drop for Addresses {
    fn drop(&mut self) {
        // SAFETY: sole owner of the successful result, before WSACleanup.
        unsafe { freeaddrinfo(self.0) };
    }
}

pub(super) fn each<T>(
    addrs: impl ToSocketAddrs,
    mut attempt: impl FnMut(SocketAddr) -> Result<T>,
) -> Result<T> {
    let mut last = ErrorKind::InvalidInput.into();
    for addr in addrs.to_socket_addrs()? {
        match attempt(addr) {
            Ok(value) => return Ok(value),
            Err(err) => last = err,
        }
    }
    Err(last)
}
