use super::*;
#[cfg(test)]
use crate::net_host::{getsockopt, ioctlsocket, select};
use core::{
    ptr,
    sync::atomic::{AtomicU32, Ordering::Acquire},
    time::Duration,
};

fn milliseconds(timeout: Option<Duration>) -> Result<u32> {
    match timeout {
        None => Ok(0),
        Some(Duration::ZERO) => Err(ErrorKind::InvalidInput.into()),
        Some(d) => {
            let ms = d.as_nanos().div_ceil(1_000_000);
            if ms >= u32::MAX as u128 {
                return Err(ErrorKind::InvalidInput.into());
            }
            Ok(ms as u32)
        }
    }
}

fn interval(d: Duration) -> Result<timeval> {
    if d.is_zero() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let micros = d.as_nanos().div_ceil(1000);
    Ok(timeval {
        tv_sec: (micros / 1_000_000)
            .try_into()
            .map_err(|_| ErrorKind::InvalidInput)?,
        tv_usec: (micros % 1_000_000) as i32,
    })
}

impl Socket {
    fn set(&self, level: i32, name: i32, value: u32) -> Result<()> {
        // SAFETY: only four-byte integer options, borrowed for this call.
        status(unsafe { setsockopt(self.raw, level, name, (&raw const value).cast(), 4) })
    }

    fn get(&self, level: i32, name: i32) -> Result<u32> {
        let mut value = 0u32;
        let mut len = 4;
        // SAFETY: writable integer and its exact capacity. Reject short output.
        status(unsafe { getsockopt(self.raw, level, name, (&raw mut value).cast(), &mut len) })?;
        if len != 4 {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(value)
    }

    fn timeout(&self, field: &AtomicU32) -> Result<Option<Duration>> {
        let ms = field.load(Acquire);
        Ok((ms != 0).then(|| Duration::from_millis(ms as u64)))
    }

    pub(super) fn nonblocking(&self, enabled: bool) -> Result<()> {
        let mut value = u32::from(enabled);
        // SAFETY: live socket, writable CE u_long for FIONBIO.
        status(unsafe { ioctlsocket(self.raw, FIONBIO, &mut value) })
    }

    fn take_error(&self) -> Result<Option<Error>> {
        let code = self.get(SOL_SOCKET, SO_ERROR)? as i32;
        Ok((code != 0).then(|| Error::from_raw_os_error(code)))
    }

    fn wait_connected(&self, timeout: timeval) -> Result<()> {
        let mut write = fd_set {
            fd_count: 1,
            fd_array: [0; 64],
        };
        write.fd_array[0] = self.raw;
        let mut except = write;
        // SAFETY: independent in/out sets for the same live socket. Winsock
        // ignores nfds, the read set is optional and timeout is normalized.
        let count = unsafe { select(1, ptr::null_mut(), &mut write, &mut except, &timeout) };
        status(count)?;
        if count == 0 {
            return Err(ErrorKind::TimedOut.into());
        }
        if let Some(error) = self.take_error()? {
            return Err(error);
        }
        if count != 1
            || except.fd_count != 0
            || write.fd_count != 1
            || write.fd_array[0] != self.raw
        {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

macro_rules! common {
    ($ty:ty) => {
        impl $ty {
            /// Share the same CE socket, including mode, options and shutdown.
            /// The last owner closes it. No independent native handle is created.
            pub fn try_clone(&self) -> Result<Self> {
                Ok(Self(Arc::clone(&self.0)))
            }

            /// Fetch and clear the pending Winsock error.
            pub fn take_error(&self) -> Result<Option<Error>> {
                self.0.take_error()
            }

            /// Set the unicast IPv4 time to live, from 1 through 255.
            /// A CE provider can reject this with Unsupported (WSAENOPROTOOPT).
            pub fn set_ttl(&self, ttl: u32) -> Result<()> {
                if !(1..=255).contains(&ttl) {
                    return Err(ErrorKind::InvalidInput.into());
                }
                self.0.set(IPPROTO_IP, IP_TTL, ttl)
            }

            /// Return the unicast IPv4 time to live.
            /// Support for reading TTL depends on the CE provider.
            pub fn ttl(&self) -> Result<u32> {
                self.0.get(IPPROTO_IP, IP_TTL)
            }
        }
    };
}

macro_rules! timeouts {
    ($ty:ty) => {
        impl $ty {
            /// Change the shared I/O policy. Nonblocking calls never wait
            /// for readiness, even with a configured timeout.
            pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
                self.0
                    .configure(&self.0.settings.nonblocking, nonblocking.into())
            }

            /// Set the shared receive deadline per call. None disables it. Positive values round up
            /// to milliseconds. Zero and values above 0xfffffffe ms are invalid.
            pub fn set_read_timeout(&self, dur: Option<Duration>) -> Result<()> {
                self.0
                    .configure(&self.0.settings.read_ms, milliseconds(dur)?)
            }
            /// Return the configured receive timeout.
            pub fn read_timeout(&self) -> Result<Option<Duration>> {
                self.0.timeout(&self.0.settings.read_ms)
            }
            /// Set the per-call send timeout with the same limits as set_read_timeout.
            pub fn set_write_timeout(&self, dur: Option<Duration>) -> Result<()> {
                self.0
                    .configure(&self.0.settings.write_ms, milliseconds(dur)?)
            }
            /// Return the configured send timeout.
            pub fn write_timeout(&self) -> Result<Option<Duration>> {
                self.0.timeout(&self.0.settings.write_ms)
            }
        }
    };
}

common!(TcpListener);
common!(TcpStream);
common!(UdpSocket);
timeouts!(TcpStream);
timeouts!(UdpSocket);

impl TcpListener {
    /// Set the native accept mode for every owner of this listener.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.0.nonblocking(nonblocking)
    }
}

impl TcpStream {
    /// Connect to one address within a positive timeout, rounded up to
    /// microseconds and limited to a signed 32-bit seconds field. Returns
    /// a blocking stream. The timeout excludes address resolution.
    pub fn connect_timeout(addr: &SocketAddr, timeout: Duration) -> Result<Self> {
        let timeout = interval(timeout)?;
        let addr = encode(*addr)?;
        let socket = Socket::new(SOCK_STREAM, IPPROTO_TCP)?;
        // This socket is private until blocking mode has been restored.
        socket.nonblocking(true)?;
        match socket.connect(&addr) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::WouldBlock => socket.wait_connected(timeout)?,
            Err(e) => return Err(e),
        }
        socket.nonblocking(false)?;
        Ok(Self(Arc::new(socket)))
    }

    /// Disable or enable Nagle's algorithm.
    pub fn set_nodelay(&self, nodelay: bool) -> Result<()> {
        self.0.set(IPPROTO_TCP, TCP_NODELAY, nodelay.into())
    }

    /// Return whether Nagle's algorithm is disabled.
    pub fn nodelay(&self) -> Result<bool> {
        Ok(self.0.get(IPPROTO_TCP, TCP_NODELAY)? != 0)
    }
}

impl UdpSocket {
    /// Allow or disallow sending IPv4 broadcasts.
    pub fn set_broadcast(&self, broadcast: bool) -> Result<()> {
        self.0.set(SOL_SOCKET, SO_BROADCAST, broadcast.into())
    }

    /// Return whether IPv4 broadcast sends are allowed.
    pub fn broadcast(&self) -> Result<bool> {
        Ok(self.0.get(SOL_SOCKET, SO_BROADCAST)? != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_conversion() {
        assert_eq!(milliseconds(None), Ok(0));
        assert!(milliseconds(Some(Duration::ZERO)).is_err());
        assert!(milliseconds(Some(Duration::from_millis(u32::MAX as u64))).is_err());
        assert_eq!(milliseconds(Some(Duration::from_nanos(1))), Ok(1));
        assert_eq!(milliseconds(Some(Duration::from_micros(1001))), Ok(2));
        assert!(interval(Duration::ZERO).is_err());
        assert!(interval(Duration::MAX).is_err());
        let t = interval(Duration::from_nanos(999_999_999)).unwrap();
        assert_eq!((t.tv_sec, t.tv_usec), (1, 0));
        assert_eq!(interval(Duration::from_nanos(1)).unwrap().tv_usec, 1);
    }
}
