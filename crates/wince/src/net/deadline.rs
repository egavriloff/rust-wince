//! CE 5.0 does not implement SO_RCVTIMEO or SO_SNDTIMEO. Once a data
//! socket needs readiness waits, leave FIONBIO enabled for its lifetime.
//! A temporary toggle could leave another owner's recv or send blocking
//! after select, or make unrelated operations spuriously return WouldBlock.

use super::*;
#[cfg(test)]
use crate::net_host::{select, ticks};
use core::{
    ptr,
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Release},
    },
};

#[derive(Debug, Default)]
pub(super) struct Settings {
    pub read_ms: AtomicU32,
    pub write_ms: AtomicU32,
    pub nonblocking: AtomicU32,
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

impl Socket {
    // Publish only after FIONBIO succeeds. Concurrent setters can only
    // request the same native mode. No lock is held over any I/O or wait.
    pub(super) fn configure(&self, field: &AtomicU32, value: u32) -> Result<()> {
        if value != 0 {
            self.nonblocking(true)?;
        }
        field.store(value, Release);
        Ok(())
    }

    pub(super) fn transfer<T>(
        &self,
        direction: Direction,
        mut attempt: impl FnMut() -> Result<T>,
    ) -> Result<T> {
        // Snapshot the policy for this operation. An explicit nonblocking
        // request wins over any timeout and always makes just one attempt.
        if self.settings.nonblocking.load(Acquire) != 0 {
            return attempt();
        }
        let mut left = match direction {
            Direction::Read => &self.settings.read_ms,
            Direction::Write => &self.settings.write_ms,
        }
        .load(Acquire);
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
