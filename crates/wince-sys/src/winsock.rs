//! CE winsock2.h, imported from WS2.dll. SOCKET is not a kernel HANDLE.
use core::ffi::c_char;

pub type SOCKET = u32;
pub const INVALID_SOCKET: SOCKET = SOCKET::MAX;
pub const SOCKET_ERROR: i32 = -1;
pub const AF_INET: i32 = 2;
pub const SOCK_STREAM: i32 = 1;
pub const IPPROTO_TCP: i32 = 6;
pub const SD_RECEIVE: i32 = 0;
pub const SD_SEND: i32 = 1;
pub const SD_BOTH: i32 = 2;

#[repr(C)]
pub struct WSADATA {
    pub wVersion: u16,
    pub wHighVersion: u16,
    pub szDescription: [c_char; 257],
    pub szSystemStatus: [c_char; 129],
    pub iMaxSockets: u16,
    pub iMaxUdpDg: u16,
    pub lpVendorInfo: *mut c_char,
}

#[repr(C)]
pub struct SOCKADDR {
    pub sa_family: u16,
    pub sa_data: [c_char; 14],
}

#[repr(C)]
#[derive(Default)]
pub struct SOCKADDR_IN {
    pub sin_family: i16,
    pub sin_port: u16,
    /// The four bytes of in_addr, in network order.
    pub sin_addr: u32,
    pub sin_zero: [c_char; 8],
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<WSADATA>() == 400 && align_of::<WSADATA>() == 4);
    assert!(offset_of!(WSADATA, wVersion) == 0);
    assert!(offset_of!(WSADATA, wHighVersion) == 2);
    assert!(offset_of!(WSADATA, szDescription) == 4);
    assert!(offset_of!(WSADATA, szSystemStatus) == 261);
    assert!(offset_of!(WSADATA, iMaxSockets) == 390);
    assert!(offset_of!(WSADATA, iMaxUdpDg) == 392);
    assert!(offset_of!(WSADATA, lpVendorInfo) == 396);
    assert!(size_of::<SOCKADDR_IN>() == 16 && align_of::<SOCKADDR_IN>() == 4);
    assert!(offset_of!(SOCKADDR_IN, sin_family) == 0);
    assert!(offset_of!(SOCKADDR_IN, sin_port) == 2);
    assert!(offset_of!(SOCKADDR_IN, sin_addr) == 4);
    assert!(offset_of!(SOCKADDR_IN, sin_zero) == 8);
    assert!(size_of::<SOCKADDR>() == 16 && align_of::<SOCKADDR>() == 2);
    assert!(offset_of!(SOCKADDR, sa_family) == 0);
    assert!(offset_of!(SOCKADDR, sa_data) == 2);
};

unsafe extern "system" {
    pub fn WSAStartup(version: u16, data: *mut WSADATA) -> i32;
    pub fn WSACleanup() -> i32;
    pub fn WSAGetLastError() -> i32;
    pub fn socket(af: i32, kind: i32, protocol: i32) -> SOCKET;
    pub fn closesocket(s: SOCKET) -> i32;
    pub fn bind(s: SOCKET, addr: *const SOCKADDR, len: i32) -> i32;
    pub fn connect(s: SOCKET, addr: *const SOCKADDR, len: i32) -> i32;
    pub fn listen(s: SOCKET, backlog: i32) -> i32;
    pub fn accept(s: SOCKET, addr: *mut SOCKADDR, len: *mut i32) -> SOCKET;
    pub fn getsockname(s: SOCKET, addr: *mut SOCKADDR, len: *mut i32) -> i32;
    pub fn getpeername(s: SOCKET, addr: *mut SOCKADDR, len: *mut i32) -> i32;
    pub fn recv(s: SOCKET, buf: *mut c_char, len: i32, flags: i32) -> i32;
    pub fn send(s: SOCKET, buf: *const c_char, len: i32, flags: i32) -> i32;
    pub fn shutdown(s: SOCKET, how: i32) -> i32;
}

pub const SOCK_DGRAM: i32 = 2;
pub const IPPROTO_UDP: i32 = 17;
pub const IPPROTO_IP: i32 = 0;
pub const SOL_SOCKET: i32 = 0xffff;
pub const SO_BROADCAST: i32 = 32;
pub const SO_SNDTIMEO: i32 = 0x1005;
pub const SO_RCVTIMEO: i32 = 0x1006;
pub const SO_ERROR: i32 = 0x1007;
pub const TCP_NODELAY: i32 = 1;
// CE uses the older option number in ws2tcpip.h.
pub const IP_TTL: i32 = 7;
pub const FIONBIO: i32 = 0x8004667eu32 as i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct fd_set {
    pub fd_count: u32,
    pub fd_array: [SOCKET; 64],
}

#[repr(C)]
pub struct timeval {
    pub tv_sec: i32,
    pub tv_usec: i32,
}

#[repr(C)]
#[derive(Default)]
pub struct addrinfo {
    pub ai_flags: i32,
    pub ai_family: i32,
    pub ai_socktype: i32,
    pub ai_protocol: i32,
    pub ai_addrlen: usize,
    pub ai_canonname: *mut c_char,
    pub ai_addr: *mut SOCKADDR,
    pub ai_next: *mut addrinfo,
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<fd_set>() == 260 && align_of::<fd_set>() == 4);
    assert!(offset_of!(fd_set, fd_count) == 0);
    assert!(offset_of!(fd_set, fd_array) == 4);
    assert!(size_of::<timeval>() == 8 && align_of::<timeval>() == 4);
    assert!(offset_of!(timeval, tv_sec) == 0);
    assert!(offset_of!(timeval, tv_usec) == 4);
    assert!(size_of::<addrinfo>() == 32 && align_of::<addrinfo>() == 4);
    assert!(offset_of!(addrinfo, ai_flags) == 0);
    assert!(offset_of!(addrinfo, ai_family) == 4);
    assert!(offset_of!(addrinfo, ai_socktype) == 8);
    assert!(offset_of!(addrinfo, ai_protocol) == 12);
    assert!(offset_of!(addrinfo, ai_addrlen) == 16);
    assert!(offset_of!(addrinfo, ai_canonname) == 20);
    assert!(offset_of!(addrinfo, ai_addr) == 24);
    assert!(offset_of!(addrinfo, ai_next) == 28);
};

unsafe extern "system" {
    pub fn getaddrinfo(
        host: *const c_char,
        service: *const c_char,
        hints: *const addrinfo,
        result: *mut *mut addrinfo,
    ) -> i32;
    pub fn freeaddrinfo(result: *mut addrinfo);
    pub fn sendto(
        s: SOCKET,
        buf: *const c_char,
        len: i32,
        flags: i32,
        addr: *const SOCKADDR,
        addrlen: i32,
    ) -> i32;
    pub fn recvfrom(
        s: SOCKET,
        buf: *mut c_char,
        len: i32,
        flags: i32,
        addr: *mut SOCKADDR,
        addrlen: *mut i32,
    ) -> i32;
    pub fn ioctlsocket(s: SOCKET, cmd: i32, value: *mut u32) -> i32;
    pub fn getsockopt(s: SOCKET, level: i32, name: i32, value: *mut c_char, len: *mut i32) -> i32;
    pub fn setsockopt(s: SOCKET, level: i32, name: i32, value: *const c_char, len: i32) -> i32;
    pub fn select(
        nfds: i32,
        read: *mut fd_set,
        write: *mut fd_set,
        except: *mut fd_set,
        timeout: *const timeval,
    ) -> i32;
}
