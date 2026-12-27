use alloc::format;
use wince::{
    io::{Error, ErrorKind},
    net::{
        IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, TcpListener, TcpStream,
    },
};

#[cfg_attr(test, test)]
pub fn addresses() {
    let v4 = Ipv4Addr::new(192, 0, 2, 1);
    let addr = SocketAddr::from((v4, 0x1234));
    assert_eq!(addr, SocketAddrV4::new(v4, 4660).into());
    assert_eq!(format!("{addr}"), "192.0.2.1:4660");
    assert_eq!("192.0.2.1:4660".parse::<SocketAddr>(), Ok(addr));
    assert_eq!(IpAddr::from(v4.octets()), addr.ip());
    let v6 = SocketAddrV6::new(Ipv6Addr::LOCALHOST, 65535, 0, 0);
    assert_eq!(format!("{v6}"), "[::1]:65535");
    assert_eq!("[::1]:65535".parse::<SocketAddrV6>(), Ok(v6));
    for bad in ["127.0.0.1:65536", "256.0.0.1:80", "::1:80"] {
        assert!(bad.parse::<SocketAddr>().is_err());
    }
    assert_eq!(
        TcpListener::bind(v6).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert_eq!(
        TcpStream::connect(v6).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    for (code, kind) in [
        (10061, ErrorKind::ConnectionRefused),
        (10060, ErrorKind::TimedOut),
        (10054, ErrorKind::ConnectionReset),
        (10999, ErrorKind::Other),
    ] {
        let err = Error::from_raw_os_error(code);
        assert_eq!(err.kind(), kind);
        assert_eq!(err.raw_os_error(), Some(code));
    }
}

#[cfg(not(test))]
use wince::{
    io::{Read, Result, Write},
    net::Shutdown,
};

#[cfg(not(test))]
fn listener() -> Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let addr = listener.local_addr()?;
    assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert!(addr.port() != 0);
    Ok(listener)
}

#[cfg(not(test))]
pub fn lifecycle() -> Result<()> {
    for _ in 0..16 {
        let first = listener()?;
        let addr = first.local_addr()?;
        let other = listener()?;
        drop(first);
        // No accepted connections, so the port can be reclaimed immediately.
        let rebound = TcpListener::bind(addr)?;
        assert_eq!(rebound.local_addr()?, addr);
        assert!(other.local_addr()? != addr);
    }
    Ok(())
}

#[cfg(not(test))]
fn pair() -> Result<(TcpStream, TcpStream)> {
    let listener = listener()?;
    let addr = listener.local_addr()?;
    let client = TcpStream::connect(addr)?;
    let (server, peer) = listener.accept()?;
    assert_eq!(peer, client.local_addr()?);
    assert_eq!(peer, server.peer_addr()?);
    assert_eq!(client.peer_addr()?, addr);
    assert_eq!(server.local_addr()?, addr);
    Ok((client, server))
}

#[cfg(not(test))]
pub fn transfer() -> Result<()> {
    let (mut client, mut server) = pair()?;
    assert_eq!(client.read(&mut [])?, 0);
    assert_eq!(server.write(&[])?, 0);
    let mut data = [0; 257];
    let mut received = [0; 257];
    for round in 0..32 {
        for (i, byte) in data.iter_mut().enumerate() {
            *byte = (i as u8).wrapping_add(round);
        }
        client.write_all(&data)?;
        client.flush()?;
        (&server).read_exact(&mut received)?;
        assert!(received == data);
        (&server).write_all(&received)?;
        client.read_exact(&mut received)?;
        assert!(received == data);
    }
    server.shutdown(Shutdown::Both)?;
    Ok(())
}

#[cfg(not(test))]
pub fn half_close() -> Result<()> {
    let (mut client, mut server) = pair()?;
    client.write_all(b"abc")?;
    client.shutdown(Shutdown::Write)?;
    let mut buf = [0; 3];
    server.read_exact(&mut buf)?;
    assert_eq!(&buf, b"abc");
    assert_eq!(server.read(&mut buf)?, 0);
    server.write_all(b"xyz")?;
    server.shutdown(Shutdown::Write)?;
    drop(server);
    client.read_exact(&mut buf)?;
    assert_eq!(&buf, b"xyz");
    assert_eq!(
        client.read_exact(&mut buf).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
    Ok(())
}

#[cfg(not(test))]
pub fn errors() -> Result<()> {
    let active = listener()?;
    let addr = active.local_addr()?;
    for _ in 0..4 {
        let err = TcpListener::bind(addr).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(10048));
        assert_eq!(err.kind(), ErrorKind::AddrInUse);
    }
    let mut client = TcpStream::connect(addr)?;
    let (_server, _) = active.accept()?;
    client.shutdown(Shutdown::Write)?;
    let err = client.write(b"x").unwrap_err();
    assert_eq!(err.raw_os_error(), Some(10058));
    assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    Ok(())
}

use wince::net::ToSocketAddrs;
#[cfg(not(test))]
use wince::{
    net::UdpSocket,
    time::{Duration, Instant},
};

#[cfg_attr(test, test)]
pub fn resolve() -> wince::io::Result<()> {
    for bad in ["localhost", "localhost:65536", ":80", "a\0b:80", "::1:80"] {
        assert_eq!(
            bad.to_socket_addrs().unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 42));
    assert_eq!("127.0.0.1:42".to_socket_addrs()?.next(), Some(addr));
    assert_eq!(
        "[::1]:42".to_socket_addrs()?.next(),
        Some((Ipv6Addr::LOCALHOST, 42).into())
    );
    assert!(("localhost", 42).to_socket_addrs()?.any(|a| a == addr));
    assert!(
        alloc::string::String::from("localhost:42")
            .to_socket_addrs()?
            .any(|a| a == addr)
    );
    Ok(())
}

#[cfg(not(test))]
fn datagram() -> Result<UdpSocket> {
    UdpSocket::bind("127.0.0.1:0")
}

#[cfg(not(test))]
pub fn udp() -> Result<()> {
    let a = datagram()?;
    let b = datagram()?;
    let dest = b.local_addr()?;
    assert!(dest.port() != 0);
    let mut buf = [0; 16];
    for packet in [&b"\x00\xffCE"[..], b"", b"last"] {
        assert_eq!(a.send_to(packet, dest)?, packet.len());
        let (n, from) = b.recv_from(&mut buf)?;
        assert_eq!(from, a.local_addr()?);
        assert_eq!(&buf[..n], packet);
    }
    Ok(())
}

#[cfg(not(test))]
pub fn udp_connected() -> Result<()> {
    let a = datagram()?;
    let b = datagram()?;
    assert_eq!(a.peer_addr().unwrap_err().kind(), ErrorKind::NotConnected);
    a.connect(b.local_addr()?)?;
    b.connect(a.local_addr()?)?;
    assert_eq!(a.peer_addr()?, b.local_addr()?);
    assert_eq!(a.send(b"ping")?, 4);
    let mut buf = [0; 4];
    assert_eq!(b.recv(&mut buf)?, 4);
    assert_eq!(&buf, b"ping");
    assert_eq!(b.send(b"pong")?, 4);
    assert_eq!(a.recv(&mut buf)?, 4);
    assert_eq!(&buf, b"pong");
    Ok(())
}

#[cfg(not(test))]
pub fn connect_timeout() -> Result<()> {
    let l = listener()?;
    let addr = l.local_addr()?;
    assert_eq!(
        TcpStream::connect_timeout(&addr, Duration::ZERO)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    let mut client = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    let (mut server, peer) = l.accept()?;
    assert_eq!(client.local_addr()?, peer);
    server.write_all(b"ok")?;
    let mut buf = [0; 2];
    client.read_exact(&mut buf)?;
    assert_eq!(&buf, b"ok");
    Ok(())
}

#[cfg(not(test))]
const LIMIT: Duration = Duration::from_millis(250);

// Keep the failing operation and raw OS code together. Return through
// socket owners first so the child releases them before recording failure.
type Probe<T = ()> = core::result::Result<T, (&'static str, Error)>;

#[cfg(not(test))]
pub fn report<T>(result: Probe<T>) -> T {
    match result {
        Ok(value) => value,
        Err((operation, error)) => {
            crate::child::io_failure(error, format_args!("{operation} {error}"))
        }
    }
}

#[cfg(not(test))]
macro_rules! op {
    ($name:literal, $call:expr) => {
        $call.map_err(|e| ($name, e))?
    };
}

#[cfg(not(test))]
fn expired(start: Instant, operation: &'static str, err: Error) -> Probe {
    if err.kind() != ErrorKind::TimedOut {
        return Err((operation, err));
    }
    // Allow coarse CE ticks, but reject an immediate error.
    assert!(start.elapsed() >= Duration::from_millis(100));
    Ok(())
}

#[cfg(not(test))]
pub fn tcp_timeout() -> Probe {
    let (mut client, _server) = op!("TCP pair", pair());
    assert_eq!(
        client
            .set_read_timeout(Some(Duration::ZERO))
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    op!(
        "TCP read timeout ioctlsocket(FIONBIO)",
        client.set_read_timeout(Some(LIMIT))
    );
    assert_eq!(op!("TCP read_timeout", client.read_timeout()), Some(LIMIT));
    op!(
        "TCP write timeout ioctlsocket(FIONBIO)",
        client.set_write_timeout(Some(LIMIT))
    );
    assert_eq!(
        op!("TCP write_timeout", client.write_timeout()),
        Some(LIMIT)
    );
    op!("TCP clear write timeout", client.set_write_timeout(None));
    assert_eq!(op!("TCP write_timeout", client.write_timeout()), None);
    let start = Instant::now();
    expired(
        start,
        "TCP recv/select(read)",
        client.read(&mut [0]).unwrap_err(),
    )
}

#[cfg(not(test))]
pub fn tcp_backpressure() -> Probe {
    let (mut client, _idle_peer) = op!("TCP pair", pair());
    op!(
        "TCP write timeout ioctlsocket(FIONBIO)",
        client.set_write_timeout(Some(LIMIT))
    );
    let block = [0x55; 4096];
    for _ in 0..1024 {
        let start = Instant::now();
        match client.write(&block) {
            Ok(n) => assert!(n > 0),
            Err(error) => return expired(start, "TCP send/select(write)", error),
        }
    }
    Err((
        "TCP send never blocked in 1024 writes",
        ErrorKind::Other.into(),
    ))
}

#[cfg(not(test))]
pub fn udp_timeout() -> Probe {
    let a = op!("UDP bind", datagram());
    assert_eq!(
        a.set_write_timeout(Some(Duration::ZERO))
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    op!(
        "UDP write timeout ioctlsocket(FIONBIO)",
        a.set_write_timeout(Some(LIMIT))
    );
    assert_eq!(op!("UDP write_timeout", a.write_timeout()), Some(LIMIT));
    op!(
        "UDP read timeout ioctlsocket(FIONBIO)",
        a.set_read_timeout(Some(LIMIT))
    );
    assert_eq!(op!("UDP read_timeout", a.read_timeout()), Some(LIMIT));
    op!("UDP clear read timeout", a.set_read_timeout(None));
    assert_eq!(op!("UDP read_timeout", a.read_timeout()), None);
    op!(
        "UDP read timeout ioctlsocket(FIONBIO)",
        a.set_read_timeout(Some(LIMIT))
    );
    let start = Instant::now();
    expired(
        start,
        "UDP recvfrom/select(read)",
        a.recv_from(&mut [0]).unwrap_err(),
    )
}

#[cfg(not(test))]
pub fn shared_timeout() -> Probe {
    let (mut client, mut peer) = op!("TCP pair", pair());
    let mut other = op!("TCP try_clone", client.try_clone());
    op!(
        "TCP read timeout ioctlsocket(FIONBIO)",
        other.set_read_timeout(Some(LIMIT))
    );
    assert_eq!(
        op!("shared read_timeout", client.read_timeout()),
        Some(LIMIT)
    );
    op!(
        "TCP nonblocking ioctlsocket(FIONBIO)",
        client.set_nonblocking(true)
    );
    assert_eq!(
        other.read(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    op!("TCP restore blocking policy", other.set_nonblocking(false));
    op!("TCP send one byte", peer.write_all(b"x"));
    // Exactly one reader can consume the byte. The other must time out,
    // even if select reported readiness to both.
    let reader = wince::thread::spawn(move || other.read(&mut [0]));
    let a = client.read(&mut [0]);
    let b = reader.join().unwrap();
    let error = match (a, b) {
        (Ok(1), Err(e)) | (Err(e), Ok(1)) => e,
        _ => {
            return Err((
                "expected one byte and one timeout",
                ErrorKind::InvalidData.into(),
            ));
        }
    };
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    op!("TCP clear read timeout", client.set_read_timeout(None));
    op!("TCP send after timeout", peer.write_all(b"y"));
    op!("TCP recv after timeout", client.read_exact(&mut [0]));
    Ok(())
}

#[cfg(not(test))]
pub fn nonblocking() -> Result<()> {
    let l = listener()?;
    l.set_nonblocking(true)?;
    assert_eq!(l.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    l.set_nonblocking(false)?;
    let mut client = TcpStream::connect(l.local_addr()?)?;
    let (mut server, _) = l.accept()?;
    client.try_clone()?.set_nonblocking(true)?;
    assert_eq!(
        client.read(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    client.set_nonblocking(false)?;
    server.write_all(b"x")?;
    client.read_exact(&mut [0])?;
    let a = datagram()?;
    a.set_nonblocking(true)?;
    assert_eq!(
        a.recv_from(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    a.set_nonblocking(false)?;
    Ok(())
}

#[cfg(not(test))]
pub fn options() -> Probe<&'static str> {
    let (client, _server) = op!("TCP pair", pair());
    op!(
        "TCP setsockopt(IPPROTO_TCP=6,TCP_NODELAY=1,true)",
        client.set_nodelay(true)
    );
    assert!(op!(
        "TCP getsockopt(IPPROTO_TCP=6,TCP_NODELAY=1) after true",
        client.nodelay()
    ));
    op!(
        "TCP setsockopt(IPPROTO_TCP=6,TCP_NODELAY=1,false)",
        client.set_nodelay(false)
    );
    assert!(!op!(
        "TCP getsockopt(IPPROTO_TCP=6,TCP_NODELAY=1) after false",
        client.nodelay()
    ));
    assert_eq!(
        op!(
            "TCP getsockopt(SOL_SOCKET=0xffff,SO_ERROR=0x1007)",
            client.take_error()
        ),
        None
    );
    let udp = op!("UDP bind", datagram());
    op!(
        "UDP setsockopt(SOL_SOCKET=0xffff,SO_BROADCAST=0x20,true)",
        udp.set_broadcast(true)
    );
    assert!(op!(
        "UDP getsockopt(SOL_SOCKET=0xffff,SO_BROADCAST=0x20) after true",
        udp.broadcast()
    ));
    op!(
        "UDP setsockopt(SOL_SOCKET=0xffff,SO_BROADCAST=0x20,false)",
        udp.set_broadcast(false)
    );
    assert!(!op!(
        "UDP getsockopt(SOL_SOCKET=0xffff,SO_BROADCAST=0x20) after false",
        udp.broadcast()
    ));
    assert_eq!(
        udp.set_ttl(256).unwrap_err(),
        ErrorKind::InvalidInput.into()
    );
    check_udp_ttl(|| udp.set_ttl(37), || udp.ttl())
}

fn check_udp_ttl(
    set: impl FnOnce() -> wince::io::Result<()>,
    get: impl Fn() -> wince::io::Result<u32>,
) -> Probe<&'static str> {
    const SET: &str = "UDP setsockopt(IPPROTO_IP=0,IP_TTL=7,37)";
    const GET: &str = "UDP getsockopt(IPPROTO_IP=0,IP_TTL=7)";
    fn unsupported(error: Error) -> bool {
        error.kind() == ErrorKind::Unsupported && error.raw_os_error() == Some(10042)
    }

    let before = match get() {
        Ok(ttl) if (1..=255).contains(&ttl) => Some(ttl),
        Ok(_) => return Err((GET, ErrorKind::InvalidData.into())),
        Err(error) if unsupported(error) => None,
        Err(error) => return Err((GET, error)),
    };
    match set() {
        Ok(()) => {
            if get().map_err(|error| (GET, error))? != 37 {
                return Err((
                    "UDP IP_TTL readback differs from 37",
                    ErrorKind::InvalidData.into(),
                ));
            }
            Ok("UDP IP_TTL set and readback verified (37)")
        }
        Err(error) if unsupported(error) => match (before, get()) {
            (Some(old), Ok(current)) if old == current => {
                Ok("UDP IP_TTL setter unsupported (WSAENOPROTOOPT 10042); getter unchanged")
            }
            (None, Err(error)) if unsupported(error) => {
                Ok("UDP IP_TTL setter and getter unsupported (WSAENOPROTOOPT 10042)")
            }
            (_, Err(error)) => Err((GET, error)),
            _ => Err((
                "UDP IP_TTL changed after rejected setter",
                ErrorKind::InvalidData.into(),
            )),
        },
        Err(error) => Err((SET, error)),
    }
}

#[cfg(test)]
#[test]
fn udp_ttl_capability() {
    use core::cell::Cell;
    let ttl = Cell::new(64);
    let no_option = Error::from_raw_os_error(10042);
    assert!(
        check_udp_ttl(|| Err(no_option), || Err(no_option))
            .unwrap()
            .contains("setter and getter")
    );
    assert!(
        check_udp_ttl(|| Err(no_option), || Ok(ttl.get()))
            .unwrap()
            .contains("getter unchanged")
    );
    assert!(
        check_udp_ttl(
            || {
                ttl.set(37);
                Ok(())
            },
            || Ok(ttl.get())
        )
        .is_ok()
    );

    ttl.set(64);
    assert!(check_udp_ttl(|| Ok(()), || Ok(ttl.get())).is_err());
    assert!(
        check_udp_ttl(
            || {
                ttl.set(37);
                Err(no_option)
            },
            || Ok(ttl.get())
        )
        .is_err()
    );
    assert!(check_udp_ttl(|| Err(ErrorKind::Unsupported.into()), || Ok(ttl.get())).is_err());
    assert!(check_udp_ttl(|| Err(Error::from_raw_os_error(10045)), || Ok(ttl.get())).is_err());
}

#[cfg(not(test))]
pub fn clones() -> Result<()> {
    let original = listener()?;
    let l = original.try_clone()?;
    drop(original);
    let addr = l.local_addr()?;
    let targets = [SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port())), addr];
    let client = TcpStream::connect(&targets[..])?;
    let (mut peer, _) = l.accept()?;
    let mut copy = client.try_clone()?;
    drop(client);
    copy.write_all(b"a")?;
    drop(copy);
    let mut buf = [0];
    peer.read_exact(&mut buf)?;
    assert_eq!(buf, [b'a']);
    assert_eq!(peer.read(&mut buf)?, 0);
    for _ in 0..8 {
        let a = datagram()?;
        let addr = a.local_addr()?;
        let b = a.try_clone()?;
        drop(a);
        assert_eq!(b.local_addr()?, addr);
        assert_eq!(
            UdpSocket::bind(addr).unwrap_err().kind(),
            ErrorKind::AddrInUse
        );
        drop(b);
        assert_eq!(UdpSocket::bind(addr)?.local_addr()?, addr);
    }
    Ok(())
}

#[cfg(not(test))]
pub fn policy_race() -> Result<()> {
    // Every visible policy is bounded. An inconsistent snapshot can hang
    // forever on the idle socket, caught by the independent supervisor.
    let socket = datagram()?;
    let limit = Some(Duration::from_millis(10));
    socket.set_read_timeout(limit)?;
    let start = wince::sync::Arc::new(wince::sync::Barrier::new(2));
    let ready = start.clone();
    let writer = socket.try_clone()?;
    let thread = wince::thread::spawn(move || -> Result<()> {
        ready.wait();
        for _ in 0..256 {
            writer.set_nonblocking(true)?;
            writer.set_read_timeout(None)?;
            wince::thread::yield_now();
            writer.set_read_timeout(limit)?;
            writer.set_nonblocking(false)?;
        }
        Ok(())
    });
    start.wait();
    for _ in 0..128 {
        let err = socket.recv_from(&mut [0]).unwrap_err();
        assert!(matches!(
            err.kind(),
            ErrorKind::TimedOut | ErrorKind::WouldBlock
        ));
        wince::thread::yield_now();
    }
    thread.join()??;
    assert_eq!(socket.read_timeout()?, limit);
    assert_eq!(
        socket.recv_from(&mut [0]).unwrap_err().kind(),
        ErrorKind::TimedOut
    );
    Ok(())
}
