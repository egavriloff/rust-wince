//! Script startup and ownership failures without linking CE imports on the host.
#![allow(non_snake_case)]
use crate::{
    io::ErrorKind,
    net::{TcpListener, TcpStream},
};
use std::cell::RefCell;
use wince_sys::winsock::*;

thread_local! {
    static SCRIPT: RefCell<(&'static str, Vec<u32>)> = RefCell::default();
}

fn failing(step: &str) -> bool {
    SCRIPT.with_borrow(|s| s.0 == step)
}

pub unsafe fn WSAStartup(version: u16, data: *mut WSADATA) -> i32 {
    if failing("startup") {
        return 10091;
    }
    // SAFETY: the wrapper supplies writable WSADATA for this call.
    unsafe { (*data).wVersion = if failing("version") { 1 } else { version } };
    0
}

pub unsafe fn WSACleanup() -> i32 {
    SCRIPT.with_borrow_mut(|s| s.1.push(0));
    0
}

pub unsafe fn WSAGetLastError() -> i32 {
    SCRIPT.with_borrow_mut(|s| s.1.push(1));
    if failing("data")
        || failing("deadline")
        || failing("refused")
        || failing("ready")
        || failing("short_option")
    {
        10035
    } else {
        10061
    }
}

pub unsafe fn socket(_: i32, _: i32, _: i32) -> SOCKET {
    if failing("socket") {
        INVALID_SOCKET
    } else {
        42
    }
}

pub unsafe fn closesocket(raw: SOCKET) -> i32 {
    SCRIPT.with_borrow_mut(|s| s.1.push(raw));
    0
}

pub unsafe fn bind(_: SOCKET, _: *const SOCKADDR, _: i32) -> i32 {
    if failing("bind") { SOCKET_ERROR } else { 0 }
}

pub unsafe fn listen(_: SOCKET, _: i32) -> i32 {
    if failing("listen") { SOCKET_ERROR } else { 0 }
}

pub unsafe fn connect(_: SOCKET, _: *const SOCKADDR, _: i32) -> i32 {
    SOCKET_ERROR
}

pub unsafe fn accept(_: SOCKET, _: *mut SOCKADDR, _: *mut i32) -> SOCKET {
    // Successful handle with malformed peer output.
    43
}

#[test]
fn failure_cleanup() {
    let addr = ([127, 0, 0, 1], 1234);
    // 1 = fetch error, 42/43 = close socket, 0 = WSACleanup.
    for (step, events) in [
        ("startup", &[][..]),
        ("version", &[0]),
        ("socket", &[1, 0]),
        ("bind", &[1, 42, 0]),
        ("listen", &[1, 42, 0]),
        ("connect", &[1, 42, 0]),
        ("peer", &[43, 0, 42, 0]),
    ] {
        SCRIPT.with_borrow_mut(|s| *s = (step, Vec::new()));
        let error = match step {
            "connect" => TcpStream::connect(addr).unwrap_err(),
            "peer" => TcpListener::bind(addr).unwrap().accept().unwrap_err(),
            _ => TcpListener::bind(addr).unwrap_err(),
        };
        match step {
            "startup" => assert_eq!(error.raw_os_error(), Some(10091)),
            "version" => assert_eq!(error.kind(), ErrorKind::Unsupported),
            "peer" => assert_eq!(error.kind(), ErrorKind::InvalidData),
            _ => assert_eq!(error.raw_os_error(), Some(10061)),
        }
        SCRIPT.with_borrow(|s| assert_eq!(s.1, events, "{step}"));
    }
}

pub unsafe fn getaddrinfo(
    _: *const core::ffi::c_char,
    _: *const core::ffi::c_char,
    _: *const addrinfo,
    out: *mut *mut addrinfo,
) -> i32 {
    if failing("lookup") {
        return 11001;
    }
    let raw = Box::new(SOCKADDR_IN {
        sin_family: AF_INET as i16,
        sin_addr: u32::from_ne_bytes([127, 0, 0, 1]),
        ..Default::default()
    });
    let node = Box::new(addrinfo {
        ai_family: AF_INET,
        ai_addrlen: if failing("short") { 15 } else { 16 },
        ai_addr: Box::into_raw(raw).cast(),
        ..Default::default()
    });
    // SAFETY: wrapper provides writable output storage.
    unsafe { *out = Box::into_raw(node) };
    0
}

pub unsafe fn freeaddrinfo(head: *mut addrinfo) {
    // SAFETY: reclaim the two boxes transferred above exactly once.
    unsafe {
        let node = Box::from_raw(head);
        drop(Box::from_raw(node.ai_addr.cast::<SOCKADDR_IN>()));
    }
    SCRIPT.with_borrow_mut(|s| s.1.push(2));
}

#[test]
fn resolver_cleanup() {
    use crate::net::ToSocketAddrs;
    for step in ["lookup", "short", "success"] {
        SCRIPT.with_borrow_mut(|s| *s = (step, Vec::new()));
        let result = "localhost:42".to_socket_addrs();
        match step {
            "lookup" => assert_eq!(result.unwrap_err().raw_os_error(), Some(11001)),
            "short" => assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData),
            _ => assert_eq!(result.unwrap().next(), Some(([127, 0, 0, 1], 42).into())),
        }
        SCRIPT.with_borrow(|s| assert_eq!(s.1, if step == "lookup" { &[0][..] } else { &[2, 0] }));
    }
}

pub unsafe fn ioctlsocket(s: SOCKET, cmd: i32, mode: *mut u32) -> i32 {
    assert_eq!((s, cmd), (42, FIONBIO));
    // SAFETY: caller provides a live mode value.
    let enabled = unsafe { *mode };
    if failing("ioctl") {
        return SOCKET_ERROR;
    }
    SCRIPT.with_borrow_mut(|s| s.1.push(10 + enabled));
    0
}

pub unsafe fn select(
    _: i32,
    read: *mut fd_set,
    write: *mut fd_set,
    except: *mut fd_set,
    timeout: *const timeval,
) -> i32 {
    if except.is_null() {
        assert_ne!(read.is_null(), write.is_null());
        let set = if read.is_null() { write } else { read };
        // SAFETY: data waits provide exactly one single-socket set and
        // either a valid timeval or a null pointer for unlimited waits.
        unsafe {
            assert_eq!((*set).fd_count, 1);
            assert_eq!((*set).fd_array[0], 42);
            let delay = if timeout.is_null() {
                0
            } else {
                (*timeout).tv_sec * 1000 + (*timeout).tv_usec / 1000
            };
            return WAITS.with_borrow_mut(|calls| {
                let (writing, expected, result) = calls.pop_front().expect("unexpected select");
                assert_eq!((!write.is_null(), delay), (writing, expected));
                result
            });
        }
    }
    assert!(read.is_null());
    // SAFETY: the wrapper provides two separate sets and a valid timeval.
    unsafe {
        assert_eq!((*timeout).tv_usec, 250000);
        assert_eq!((*write).fd_array[0], 42);
        assert_eq!((*except).fd_count, 1);
        if failing("refused") {
            (*write).fd_count = 0;
        } else {
            (*except).fd_count = 0;
        }
    }
    if failing("deadline") { 0 } else { 1 }
}

pub unsafe fn getsockopt(
    _: SOCKET,
    level: i32,
    name: i32,
    value: *mut core::ffi::c_char,
    len: *mut i32,
) -> i32 {
    assert_eq!((level, name), (SOL_SOCKET, SO_ERROR));
    // SAFETY: four writable bytes backed by u32 and an in/out length.
    unsafe {
        assert_eq!(*len, 4);
        *value.cast::<u32>() = if failing("refused") { 10061 } else { 0 };
        if failing("short_option") {
            *len = 2;
        }
    }
    0
}

#[test]
fn pending_connect() {
    let addr = ([127, 0, 0, 1], 42).into();
    for step in ["deadline", "refused", "short_option", "ready"] {
        SCRIPT.with_borrow_mut(|s| *s = (step, Vec::new()));
        let result = TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(250));
        match step {
            "deadline" => assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut),
            "refused" => assert_eq!(result.unwrap_err().raw_os_error(), Some(10061)),
            "short_option" => assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData),
            _ => {
                let stream = result.unwrap();
                let clone = stream.try_clone().unwrap();
                drop(stream);
                SCRIPT.with_borrow(|s| assert_eq!(s.1, [11, 1, 10]));
                drop(clone);
            }
        }
        let expected = if step == "ready" {
            &[11, 1, 10, 42, 0][..]
        } else {
            &[11, 1, 42, 0]
        };
        SCRIPT.with_borrow(|s| assert_eq!(s.1, expected));
    }
}

thread_local! {
    static TICK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    // Expected direction, milliseconds and result of each readiness call.
    static WAITS: RefCell<std::collections::VecDeque<(bool,i32,i32)>> = RefCell::default();
    static ATTEMPTS: RefCell<std::collections::VecDeque<i32>> = RefCell::default();
}

pub fn ticks() -> u32 {
    TICK.with(|t| t.replace(t.get().wrapping_add(10)))
}

pub unsafe fn recv(_: SOCKET, _: *mut core::ffi::c_char, _: i32, _: i32) -> i32 {
    ATTEMPTS.with_borrow_mut(|a| a.pop_front().expect("unexpected recv"))
}

pub unsafe fn send(_: SOCKET, _: *const core::ffi::c_char, _: i32, _: i32) -> i32 {
    ATTEMPTS.with_borrow_mut(|a| a.pop_front().expect("unexpected send"))
}

#[test]
fn shared_deadline() {
    use crate::net::UdpSocket;
    use core::time::Duration;
    SCRIPT.with_borrow_mut(|s| *s = ("data", Vec::new()));
    let socket = UdpSocket::bind(([127, 0, 0, 1], 0)).unwrap();
    let clone = socket.try_clone().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    clone
        .set_write_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    TICK.with(|t| t.set(u32::MAX - 5));
    // Another reader consumes readiness. A second wait only gets the
    // remaining budget. The write takes a separate, shorter timeout.
    WAITS.with_borrow_mut(|q| {
        q.extend([(false, 90, 1), (false, 80, 0), (true, 40, 1), (false, 0, 1)])
    });
    ATTEMPTS.with_borrow_mut(|q| q.extend([-1, -1, -1, 1, -1, -1, 0]));
    assert_eq!(
        clone.recv(&mut [0]).unwrap_err().kind(),
        ErrorKind::TimedOut
    );
    assert_eq!(socket.send(b"x").unwrap(), 1);
    socket.set_nonblocking(true).unwrap();
    assert_eq!(
        clone.recv(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    clone.set_nonblocking(false).unwrap();
    socket.set_read_timeout(None).unwrap();
    assert_eq!(clone.recv(&mut [0]).unwrap(), 0);
    WAITS.with_borrow(|q| assert!(q.is_empty()));
    ATTEMPTS.with_borrow(|q| assert!(q.is_empty()));
    SCRIPT.with_borrow(|s| assert!(!s.1.contains(&10)));
}

#[test]
fn failed_mode_change() {
    use crate::net::UdpSocket;
    SCRIPT.with_borrow_mut(|s| *s = ("ioctl", Vec::new()));
    let socket = UdpSocket::bind(([127, 0, 0, 1], 0)).unwrap();
    let e = socket
        .set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap_err();
    assert_eq!(e.raw_os_error(), Some(10061));
    assert_eq!(socket.read_timeout(), Ok(None));
}

#[test]
fn readiness_error() {
    use crate::net::UdpSocket;
    SCRIPT.with_borrow_mut(|s| *s = ("data", Vec::new()));
    let socket = UdpSocket::bind(([127, 0, 0, 1], 0)).unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    WAITS.with_borrow_mut(|q| q.push_back((false, 90, SOCKET_ERROR)));
    ATTEMPTS.with_borrow_mut(|q| q.push_back(SOCKET_ERROR));
    // Even a WouldBlock from select itself must escape the retry loop.
    assert_eq!(
        socket.recv(&mut [0]).unwrap_err().raw_os_error(),
        Some(10035)
    );
}

#[test]
fn bounded_during_mode_changes() {
    use crate::net::UdpSocket;
    use std::{sync::Barrier, time::Duration};
    SCRIPT.with_borrow_mut(|s| *s = ("data", Vec::new()));
    let socket = UdpSocket::bind(([127, 0, 0, 1], 0)).unwrap();
    let limit = Some(Duration::from_millis(100));
    let start = Barrier::new(2);
    for writing in [false, true] {
        let set = if writing {
            UdpSocket::set_write_timeout
        } else {
            UdpSocket::set_read_timeout
        };
        set(&socket, limit).unwrap();
        let other = socket.try_clone().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                for _ in 0..512 {
                    other.set_nonblocking(true).unwrap();
                    set(&other, None).unwrap();
                    std::thread::yield_now();
                    set(&other, limit).unwrap();
                    other.set_nonblocking(false).unwrap();
                }
            });
            start.wait();
            for _ in 0..512 {
                // Script one WouldBlock. An unlimited select would request
                // zero instead of the remaining 90 ms and fail the mock.
                ATTEMPTS.with_borrow_mut(|q| q.push_back(SOCKET_ERROR));
                WAITS.with_borrow_mut(|q| q.push_back((writing, 90, 0)));
                let result = if writing {
                    socket.send(b"x")
                } else {
                    socket.recv(&mut [0])
                };
                let timed = WAITS.with_borrow_mut(|q| q.pop_front().is_none());
                let expected = if timed {
                    ErrorKind::TimedOut
                } else {
                    ErrorKind::WouldBlock
                };
                assert_eq!(result.unwrap_err().kind(), expected);
            }
        });
    }
}
