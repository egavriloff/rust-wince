//! CE 5.0 does not implement SO_RCVTIMEO or SO_SNDTIMEO. Once a data
//! socket needs readiness waits, leave FIONBIO enabled for its lifetime.
//! A temporary toggle could leave another owner's recv or send blocking
//! after select, or make unrelated operations spuriously return WouldBlock.

use super::*;
#[cfg(test)]
use crate::net_host::{select, ticks};
#[cfg(not(test))]
use crate::sync::{Mutex, MutexGuard};
use core::ptr;
#[cfg(test)]
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Default)]
struct Policy {
    read_ms: u32,
    write_ms: u32,
    nonblocking: bool,
}

#[derive(Default)]
pub(super) struct Settings(Mutex<Policy>);

impl Settings {
    fn lock(&self) -> Result<MutexGuard<'_, Policy>> {
        #[cfg(not(test))]
        return self.0.lock();
        #[cfg(test)]
        self.0.lock().map_err(|_| ErrorKind::Other.into())
    }

    fn snapshot(&self) -> Result<Policy> {
        Ok(*self.lock()?)
    }
}

impl core::fmt::Debug for Settings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Settings").finish_non_exhaustive()
    }
}

#[cfg(not(test))]
fn ticks() -> u32 {
    // SAFETY: CE uptime counter takes no pointers and wraps modulo 2^32.
    unsafe { wince_sys::coredll::GetTickCount() }
}

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Read,
    Write,
}

pub(super) enum Setting {
    Nonblocking(bool),
    Timeout(Direction, u32),
}

impl Policy {
    fn timeout(&self, direction: Direction) -> u32 {
        match direction {
            Direction::Read => self.read_ms,
            Direction::Write => self.write_ms,
        }
    }
}

impl Socket {
    // Publish only after FIONBIO succeeds. Concurrent setters can only
    // request the same native mode. No lock is held over any I/O or wait.
    pub(super) fn configure(&self, setting: Setting) -> Result<()> {
        if matches!(
            setting,
            Setting::Nonblocking(true) | Setting::Timeout(_, 1..)
        ) {
            self.nonblocking(true)?;
        }
        let mut policy = self.settings.lock()?;
        match setting {
            Setting::Timeout(Direction::Read, ms) => policy.read_ms = ms,
            Setting::Timeout(Direction::Write, ms) => policy.write_ms = ms,
            Setting::Nonblocking(enabled) => policy.nonblocking = enabled,
        }
        Ok(())
    }

    pub(super) fn timeout_ms(&self, direction: Direction) -> Result<u32> {
        Ok(self.settings.snapshot()?.timeout(direction))
    }

    pub(super) fn transfer<T>(
        &self,
        direction: Direction,
        mut attempt: impl FnMut() -> Result<T>,
    ) -> Result<T> {
        // Snapshot the policy for this operation. An explicit nonblocking
        // request wins over any timeout and always makes just one attempt.
        let policy = self.settings.snapshot()?;
        if policy.nonblocking {
            return attempt();
        }
        let mut left = policy.timeout(direction);
        let timed = left != 0;
        let mut previous = if timed { ticks() } else { 0 };
        loop {
            match attempt() {
                Err(e) if e.kind() == ErrorKind::WouldBlock => (),
                result => return result,
            }
            // Readiness is a hint. Another clone can consume it between
            // select and the next nonblocking attempt. Never restart the clock.
            loop {
                if timed {
                    let now = ticks();
                    left = left.saturating_sub(now.wrapping_sub(previous));
                    previous = now;
                    if left == 0 {
                        return Err(ErrorKind::TimedOut.into());
                    }
                }
                // Bound native timeval conversions and sample the wrapping
                // clock periodically even for multi-day timeouts.
                let slice = left.min(60_000);
                if self.ready(direction, slice)? {
                    break;
                }
                if !timed {
                    return Err(ErrorKind::InvalidData.into());
                }
                if slice == left {
                    return Err(ErrorKind::TimedOut.into());
                }
            }
        }
    }

    fn ready(&self, direction: Direction, ms: u32) -> Result<bool> {
        let mut set = fd_set {
            fd_count: 1,
            fd_array: [0; 64],
        };
        set.fd_array[0] = self.raw;
        let (read, write) = match direction {
            Direction::Read => (&raw mut set, ptr::null_mut()),
            Direction::Write => (ptr::null_mut(), &raw mut set),
        };
        let interval = timeval {
            tv_sec: (ms / 1000) as i32,
            tv_usec: ((ms % 1000) * 1000) as i32,
        };
        let timeout = if ms == 0 {
            ptr::null()
        } else {
            &raw const interval
        };
        // SAFETY: exactly one live, writable single-socket set and an
        // optional borrowed timeval. Winsock ignores the first argument.
        let count = unsafe { select(1, read, write, ptr::null_mut(), timeout) };
        status(count)?;
        match count {
            0 => Ok(false),
            1 if set.fd_count == 1 && set.fd_array[0] == self.raw => Ok(true),
            _ => Err(ErrorKind::InvalidData.into()),
        }
    }
}

#[cfg(test)]
#[test]
fn coherent_mode_and_timeout() {
    use core::time::Duration;
    let socket = UdpSocket::bind(([127, 0, 0, 1], 0)).unwrap();
    let other = socket.try_clone().unwrap();
    for direction in [Direction::Read, Direction::Write] {
        let set = match direction {
            Direction::Read => UdpSocket::set_read_timeout,
            Direction::Write => UdpSocket::set_write_timeout,
        };
        set(&socket, Some(Duration::from_millis(37))).unwrap();
        other.set_nonblocking(false).unwrap();
        let sampled = socket.0.settings.snapshot().unwrap();
        assert!(!sampled.nonblocking);
        // Force both updates between interpreting mode and using its budget.
        other.set_nonblocking(true).unwrap();
        set(&other, None).unwrap();
        assert_eq!(sampled.timeout(direction), 37);
        let next = socket.0.settings.snapshot().unwrap();
        assert!(next.nonblocking);
        assert_eq!(next.timeout(direction), 0);
    }
}
