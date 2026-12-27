//! IPv4 TCP and UDP on Windows CE Winsock 2.
//!
//! Numeric addresses and lists work offline. Hostname resolution can block.
//! IPv6 is supported for portable address operations only. Transport returns
//! [ErrorKind::Unsupported] for an IPv6 endpoint. Bind and connect try each
//! resolved address until success. UDP send_to uses only the first.
//!
//! Sockets start in blocking mode. Clones share a native socket, including
//! all options and pending I/O. CE data timeouts use nonblocking attempts
//! and select. Each data call samples mode and timeout together at entry.
//! Later changes do not cancel that call or reset its budget.
//! Explicit nonblocking mode takes precedence. Unsupported native socket
//! options return the provider error.
//! Drop closes the socket on last use before releasing its Winsock reference.
//! Native errors retain their code in [Error::raw_os_error].

mod addr;
mod deadline;
mod options;
mod udp;

pub use addr::ToSocketAddrs;
use addr::each;
use alloc::sync::Arc;
pub use core::net::{
    AddrParseError, IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6,
};
use deadline::{Direction, Settings};
pub use udp::UdpSocket;

use crate::io::{Error, ErrorKind, Read, Result, Write};
#[cfg(test)]
use crate::net_host::{
    WSACleanup, WSAGetLastError, WSAStartup, accept, bind, closesocket, connect, listen, recv,
    send, socket,
};
use wince_sys::winsock::*;

const ADDR_LEN: i32 = size_of::<SOCKADDR_IN>() as i32;

fn encode(addr: SocketAddr) -> Result<SOCKADDR_IN> {
    let SocketAddr::V4(addr) = addr else {
        return Err(ErrorKind::Unsupported.into());
    };
    Ok(SOCKADDR_IN {
        sin_family: AF_INET as i16,
        sin_port: addr.port().to_be(),
        sin_addr: u32::from_ne_bytes(addr.ip().octets()),
        sin_zero: [0; 8],
    })
}

fn decode(addr: SOCKADDR_IN, len: i32) -> Result<SocketAddr> {
    if len != ADDR_LEN || addr.sin_family != AF_INET as i16 {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok((addr.sin_addr.to_ne_bytes(), u16::from_be(addr.sin_port)).into())
}

fn last_error() -> Error {
    // SAFETY: called on the failing thread before any cleanup or other OS call.
    Error::from_raw_os_error(unsafe { WSAGetLastError() })
}

fn status(result: i32) -> Result<()> {
    if result == SOCKET_ERROR {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn transferred(result: i32, len: i32) -> Result<usize> {
    status(result)?;
    if !(0..=len).contains(&result) {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(result as usize)
}

#[derive(Debug)]
struct Winsock;

impl Winsock {
    fn start() -> Result<Self> {
        const VERSION: u16 = 2; // MAKEWORD(2, 0)
        // SAFETY: all fields admit zero, including the unused vendor pointer.
        let mut data: WSADATA = unsafe { core::mem::zeroed() };
        // SAFETY: writable WSADATA lives through this synchronous call.
        let code = unsafe { WSAStartup(VERSION, &mut data) };
        if code != 0 {
            return Err(Error::from_raw_os_error(code));
        }
        let guard = Self;
        if data.wVersion != VERSION {
            return Err(ErrorKind::Unsupported.into());
        }
        Ok(guard)
    }
}

impl Drop for Winsock {
    fn drop(&mut self) {
        // SAFETY: exactly one matching successful startup, even on version mismatch.
        unsafe { WSACleanup() };
    }
}

#[derive(Debug)]
struct Socket {
    raw: SOCKET,
    _winsock: Winsock,
    settings: Settings,
}

impl Socket {
    // Only called with the fresh result of socket or accept.
    fn own(raw: SOCKET, guard: Winsock) -> Result<Self> {
        if raw == INVALID_SOCKET {
            return Err(last_error());
        }
        Ok(Self {
            raw,
            _winsock: guard,
            settings: Settings::default(),
        })
    }

    fn new(kind: i32, protocol: i32) -> Result<Self> {
        let guard = Winsock::start()?;
        // SAFETY: Winsock is active and the result is immediately owned.
        Self::own(unsafe { socket(AF_INET, kind, protocol) }, guard)
    }

    fn bound(addr: SocketAddr, kind: i32, protocol: i32) -> Result<Self> {
        let addr = encode(addr)?;
        let socket = Self::new(kind, protocol)?;
        // SAFETY: initialized IPv4 address borrowed for the synchronous call.
        status(unsafe { bind(socket.raw, (&raw const addr).cast(), ADDR_LEN) })?;
        Ok(socket)
    }

    fn connect(&self, addr: &SOCKADDR_IN) -> Result<()> {
        // SAFETY: live socket, complete IPv4 address valid through connect.
        status(unsafe { connect(self.raw, core::ptr::from_ref(addr).cast(), ADDR_LEN) })
    }

    fn address(&self, peer: bool) -> Result<SocketAddr> {
        let mut addr = SOCKADDR_IN::default();
        let mut len = ADDR_LEN;
        let query = if peer { getpeername } else { getsockname };
        // SAFETY: self keeps the IPv4 socket live. Both output buffers are
        // writable and len advertises exactly the capacity of addr.
        status(unsafe { query(self.raw, (&raw mut addr).cast(), &mut len) })?;
        decode(addr, len)
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        // SAFETY: unique close of a valid socket. Fields drop after this call.
        unsafe { closesocket(self.raw) };
    }
}

/// Directions to disable on a TCP connection.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Shutdown {
    Read,
    Write,
    Both,
}

/// An IPv4 connection. Reads and writes may be partial. Flush is
/// a no-op because the SDK adds no buffering. Serialize concurrent writers
/// to avoid interleaving data.
#[derive(Debug)]
pub struct TcpStream(Arc<Socket>);

impl TcpStream {
    /// Connect to the first reachable endpoint.
    pub fn connect<A: ToSocketAddrs>(addr: A) -> Result<Self> {
        each(addr, |addr| {
            let addr = encode(addr)?;
            let socket = Socket::new(SOCK_STREAM, IPPROTO_TCP)?;
            socket.connect(&addr)?;
            Ok(Self(Arc::new(socket)))
        })
    }

    /// Return the remote endpoint.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        self.0.address(true)
    }

    /// Return the local endpoint.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.0.address(false)
    }

    /// Disable one or both directions without closing the socket. Subsequent
    /// reads after local read shutdown can return Winsock's WSAESHUTDOWN.
    /// A graceful peer write shutdown yields EOF after buffered bytes.
    pub fn shutdown(&self, how: Shutdown) -> Result<()> {
        let direction = match how {
            Shutdown::Read => SD_RECEIVE,
            Shutdown::Write => SD_SEND,
            Shutdown::Both => SD_BOTH,
        };
        // SAFETY: live socket and a valid SD_* direction.
        status(unsafe { shutdown(self.0.raw, direction) })
    }
}

impl Read for &TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = buf.len().min(i32::MAX as usize) as i32;
        self.0.transfer(Direction::Read, || {
            // SAFETY: live socket, exclusive writable prefix for this blocking call.
            transferred(
                unsafe { recv(self.0.raw, buf.as_mut_ptr().cast(), len, 0) },
                len,
            )
        })
    }
}

impl Write for &TcpStream {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = buf.len().min(i32::MAX as usize) as i32;
        self.0.transfer(Direction::Write, || {
            // SAFETY: live socket, initialized readable prefix until send returns.
            transferred(
                unsafe { send(self.0.raw, buf.as_ptr().cast(), len, 0) },
                len,
            )
        })
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Read for TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (&*self).read(buf)
    }
}

impl Write for TcpStream {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&*self).write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        (&*self).flush()
    }
}

/// An IPv4 listening socket.
#[derive(Debug)]
pub struct TcpListener(Arc<Socket>);

impl TcpListener {
    /// Bind and start listening. Pass port zero for a system-assigned port.
    pub fn bind<A: ToSocketAddrs>(addr: A) -> Result<Self> {
        each(addr, |addr| {
            let socket = Socket::bound(addr, SOCK_STREAM, IPPROTO_TCP)?;
            // SAFETY: bound TCP socket, small positive pending connection backlog.
            status(unsafe { listen(socket.raw, 5) })?;
            Ok(Self(Arc::new(socket)))
        })
    }

    /// Return the bound endpoint, including the assigned port.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.0.address(false)
    }

    /// Wait for a connection and return its independently owned stream and peer.
    pub fn accept(&self) -> Result<(TcpStream, SocketAddr)> {
        let guard = Winsock::start()?;
        let mut addr = SOCKADDR_IN::default();
        let mut len = ADDR_LEN;
        // SAFETY: live listener, writable IPv4 output and capacity. Take
        // ownership before validating the peer so malformed output also closes.
        let raw = unsafe { accept(self.0.raw, (&raw mut addr).cast(), &mut len) };
        let socket = Socket::own(raw, guard)?;
        Ok((TcpStream(Arc::new(socket)), decode(addr, len)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_address() {
        let addr = SocketAddr::from(([1, 2, 128, 255], 0x1234));
        let raw = encode(addr).unwrap();
        assert_eq!(raw.sin_addr.to_ne_bytes(), [1, 2, 128, 255]);
        assert_eq!(raw.sin_port.to_ne_bytes(), [0x12, 0x34]);
        assert_eq!(decode(raw, 16), Ok(addr));
        for len in [-1, 0, 15, 17] {
            assert_eq!(
                decode(encode(addr).unwrap(), len).unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
        assert!(decode(SOCKADDR_IN::default(), 16).is_err());
    }

    #[test]
    fn transfer_bounds() {
        assert_eq!(transferred(0, 1), Ok(0));
        assert_eq!(transferred(2, 3), Ok(2));
        assert!(transferred(4, 3).is_err());
        assert!(transferred(-2, 3).is_err());
    }
}
