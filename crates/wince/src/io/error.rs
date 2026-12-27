use core::fmt;
use wince_sys::coredll::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    NotFound,
    PermissionDenied,
    ConnectionRefused,
    ConnectionReset,
    ConnectionAborted,
    NotConnected,
    AddrInUse,
    AddrNotAvailable,
    NetworkDown,
    NetworkUnreachable,
    HostUnreachable,
    BrokenPipe,
    TimedOut,
    AlreadyExists,
    InvalidInput,
    InvalidData,
    UnexpectedEof,
    WriteZero,
    Interrupted,
    WouldBlock,
    OutOfMemory,
    StorageFull,
    Unsupported,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    kind: ErrorKind,
    raw: Option<i32>,
}

impl Error {
    pub fn from_raw_os_error(code: i32) -> Self {
        let kind = match code as u32 {
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => ErrorKind::NotFound,
            ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION => ErrorKind::PermissionDenied,
            ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS => ErrorKind::AlreadyExists,
            ERROR_INVALID_PARAMETER => ErrorKind::InvalidInput,
            ERROR_HANDLE_EOF => ErrorKind::UnexpectedEof,
            ERROR_NOT_ENOUGH_MEMORY | ERROR_OUTOFMEMORY => ErrorKind::OutOfMemory,
            ERROR_DISK_FULL => ErrorKind::StorageFull,
            // Winsock errors (WSABASEERR + errno). Preserve even unknown codes.
            10004 => ErrorKind::Interrupted,
            10013 => ErrorKind::PermissionDenied,
            10022 => ErrorKind::InvalidInput,
            10035 => ErrorKind::WouldBlock,
            10042..=10047 | 10092 => ErrorKind::Unsupported,
            10048 => ErrorKind::AddrInUse,
            10049 => ErrorKind::AddrNotAvailable,
            10050 => ErrorKind::NetworkDown,
            10051 => ErrorKind::NetworkUnreachable,
            10053 => ErrorKind::ConnectionAborted,
            10054 => ErrorKind::ConnectionReset,
            10057 => ErrorKind::NotConnected,
            10058 => ErrorKind::BrokenPipe,
            10060 => ErrorKind::TimedOut,
            10061 => ErrorKind::ConnectionRefused,
            10064 | 10065 => ErrorKind::HostUnreachable,
            11001 | 11004 => ErrorKind::NotFound,
            _ => ErrorKind::Other,
        };

        Self {
            kind,
            raw: Some(code),
        }
    }

    pub fn last_os_error() -> Self {
        Self::from_raw_os_error(unsafe { GetLastError() } as i32)
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn raw_os_error(&self) -> Option<i32> {
        self.raw
    }
}

impl From<ErrorKind> for Error {
    fn from(kind: ErrorKind) -> Self {
        Self { kind, raw: None }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.raw {
            Some(code) => write!(f, "{:?} (os error {})", self.kind, code),
            None => write!(f, "{:?}", self.kind),
        }
    }
}

impl core::error::Error for Error {}
