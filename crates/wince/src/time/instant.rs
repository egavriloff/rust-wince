use core::ops::{Add, AddAssign, Sub, SubAssign};

use wince_sys::time::{LARGE_INTEGER, QueryPerformanceCounter, QueryPerformanceFrequency};

use super::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(Duration);

impl Instant {
    pub fn now() -> Self {
        let mut counter = LARGE_INTEGER { QuadPart: 0 };
        let mut frequency = LARGE_INTEGER { QuadPart: 0 };

        unsafe {
            assert!(QueryPerformanceFrequency(&mut frequency) != 0);
            assert!(QueryPerformanceCounter(&mut counter) != 0);

            let counter = counter.QuadPart;
            let frequency = frequency.QuadPart;

            assert!(counter >= 0);
            assert!(frequency > 0);

            let counter = counter as u64;
            let frequency = frequency as u64;

            let secs = counter / frequency;
            let nanos = ((counter % frequency) as u128 * 1_000_000_000 / frequency as u128) as u32;

            Self(Duration::new(secs, nanos))
        }
    }

    pub fn elapsed(&self) -> Duration {
        Self::now().duration_since(*self)
    }

    pub fn duration_since(&self, earlier: Self) -> Duration {
        self.saturating_duration_since(earlier)
    }

    pub fn checked_duration_since(&self, earlier: Self) -> Option<Duration> {
        self.0.checked_sub(earlier.0)
    }

    pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    pub fn checked_add(&self, duration: Duration) -> Option<Self> {
        self.0.checked_add(duration).map(Self)
    }

    pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
        self.0.checked_sub(duration).map(Self)
    }
}

impl Add<Duration> for Instant {
    type Output = Self;

    fn add(self, duration: Duration) -> Self {
        Self(self.0 + duration)
    }
}

impl Sub<Duration> for Instant {
    type Output = Self;

    fn sub(self, duration: Duration) -> Self {
        Self(self.0 - duration)
    }
}

impl Sub<Instant> for Instant {
    type Output = Duration;

    fn sub(self, earlier: Instant) -> Duration {
        self.duration_since(earlier)
    }
}

impl AddAssign<Duration> for Instant {
    fn add_assign(&mut self, duration: Duration) {
        *self = *self + duration;
    }
}

impl SubAssign<Duration> for Instant {
    fn sub_assign(&mut self, duration: Duration) {
        *self = *self - duration;
    }
}
