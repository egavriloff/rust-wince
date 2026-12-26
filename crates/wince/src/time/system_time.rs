use core::mem::MaybeUninit;
use core::ops::{Add, AddAssign, Sub, SubAssign};

use wince_sys::time::{GetSystemTime, SystemTimeToFileTime};

use super::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemTime(Duration);

pub const UNIX_EPOCH: SystemTime = SystemTime(Duration::from_secs(11_644_473_600));

#[derive(Clone, Debug)]
pub struct SystemTimeError(Duration);

impl SystemTime {
    pub const UNIX_EPOCH: Self = UNIX_EPOCH;

    pub fn now() -> Self {
        unsafe {
            let mut time = MaybeUninit::uninit();
            GetSystemTime(time.as_mut_ptr());

            let mut filetime = MaybeUninit::uninit();

            assert!(SystemTimeToFileTime(time.as_ptr(), filetime.as_mut_ptr(),) != 0);

            let filetime = filetime.assume_init();

            Self::from_filetime(filetime)
        }
    }

    pub(crate) fn from_filetime(time: wince_sys::types::FILETIME) -> Self {
        let ticks = ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64;
        Self(Duration::new(
            ticks / 10_000_000,
            ((ticks % 10_000_000) * 100) as u32,
        ))
    }

    pub(crate) fn to_filetime(self) -> crate::io::Result<wince_sys::types::FILETIME> {
        let ticks = self
            .0
            .as_secs()
            .checked_mul(10_000_000)
            .and_then(|n| n.checked_add((self.0.subsec_nanos() / 100) as u64))
            .filter(|&n| n != u64::MAX && n != 0)
            .ok_or(crate::io::ErrorKind::InvalidInput)?;
        Ok(wince_sys::types::FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        })
    }

    pub fn duration_since(&self, earlier: Self) -> Result<Duration, SystemTimeError> {
        self.0
            .checked_sub(earlier.0)
            .ok_or_else(|| SystemTimeError(earlier.0 - self.0))
    }

    pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
        Self::now().duration_since(*self)
    }

    pub fn checked_add(&self, duration: Duration) -> Option<Self> {
        self.0.checked_add(duration).map(Self)
    }

    pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
        self.0.checked_sub(duration).map(Self)
    }
}

impl SystemTimeError {
    pub fn duration(&self) -> Duration {
        self.0
    }
}

impl core::fmt::Display for SystemTimeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("second time provided was later than self")
    }
}

impl core::error::Error for SystemTimeError {}

impl Add<Duration> for SystemTime {
    type Output = Self;

    fn add(self, duration: Duration) -> Self {
        self.checked_add(duration)
            .expect("overflow when adding duration to system time")
    }
}

impl Sub<Duration> for SystemTime {
    type Output = Self;

    fn sub(self, duration: Duration) -> Self {
        self.checked_sub(duration)
            .expect("overflow when subtracting duration from system time")
    }
}

impl AddAssign<Duration> for SystemTime {
    fn add_assign(&mut self, duration: Duration) {
        *self = *self + duration;
    }
}

impl SubAssign<Duration> for SystemTime {
    fn sub_assign(&mut self, duration: Duration) {
        *self = *self - duration;
    }
}
