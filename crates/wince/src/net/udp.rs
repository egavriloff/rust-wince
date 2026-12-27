use super::*;

/// An IPv4 datagram socket. A zero-byte receive can represent an empty
/// datagram. CE may return WSAEMSGSIZE and discard excess bytes when a
/// receive buffer is too small. Datagram sends are never split by the SDK.
#[derive(Debug)]
pub struct UdpSocket(pub(super) Arc<Socket>);

impl UdpSocket {
    /// Bind to the first available endpoint. Port zero requests a free port.
    pub fn bind<A: ToSocketAddrs>(addr: A) -> Result<Self> {
        each(addr, |addr| {
            Ok(Self(Arc::new(Socket::bound(
                addr,
                SOCK_DGRAM,
                IPPROTO_UDP,
            )?)))
        })
    }

    /// Set the default destination and restrict incoming datagrams to that peer.
    pub fn connect<A: ToSocketAddrs>(&self, addr: A) -> Result<()> {
        each(addr, |addr| self.0.connect(&encode(addr)?))
    }

    /// Return the bound local endpoint.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.0.address(false)
    }

    /// Return the connected peer, or a native error when unconnected.
    pub fn peer_addr(&self) -> Result<SocketAddr> {
        self.0.address(true)
    }

    /// Send one datagram to the first resolved destination.
    pub fn send_to<A: ToSocketAddrs>(&self, buf: &[u8], addr: A) -> Result<usize> {
        let addr = encode(
            addr.to_socket_addrs()?
                .next()
                .ok_or(ErrorKind::InvalidInput)?,
        )?;
        let len = length(buf.len())?;
        self.0.transfer(Direction::Write, || {
            // SAFETY: live socket and initialized payload and destination for this call.
            let n = unsafe {
                sendto(
                    self.0.raw,
                    buf.as_ptr().cast(),
                    len,
                    0,
                    (&raw const addr).cast(),
                    ADDR_LEN,
                )
            };
            transferred(n, len)
        })
    }

    /// Receive a datagram and its source address.
    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, SocketAddr)> {
        let len = length(buf.len())?;
        self.0.transfer(Direction::Read, || {
            let mut addr = SOCKADDR_IN::default();
            let mut addrlen = ADDR_LEN;
            // SAFETY: disjoint writable payload, address and capacity, all live
            // through recvfrom. Check both lengths before exposing the results.
            let n = unsafe {
                recvfrom(
                    self.0.raw,
                    buf.as_mut_ptr().cast(),
                    len,
                    0,
                    (&raw mut addr).cast(),
                    &mut addrlen,
                )
            };
            Ok((transferred(n, len)?, decode(addr, addrlen)?))
        })
    }

    /// Send one datagram to the connected peer.
    pub fn send(&self, buf: &[u8]) -> Result<usize> {
        let len = length(buf.len())?;
        self.0.transfer(Direction::Write, || {
            // SAFETY: live socket and initialized bytes borrowed for the call.
            transferred(
                unsafe { send(self.0.raw, buf.as_ptr().cast(), len, 0) },
                len,
            )
        })
    }

    /// Receive one datagram from the connected peer.
    pub fn recv(&self, buf: &mut [u8]) -> Result<usize> {
        let len = length(buf.len())?;
        self.0.transfer(Direction::Read, || {
            // SAFETY: live socket and exclusive output buffer of the supplied length.
            transferred(
                unsafe { recv(self.0.raw, buf.as_mut_ptr().cast(), len, 0) },
                len,
            )
        })
    }
}

fn length(len: usize) -> Result<i32> {
    len.try_into().map_err(|_| ErrorKind::InvalidInput.into())
}
