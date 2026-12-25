mod spawn;

pub use spawn::{JoinHandle, spawn, try_spawn};

use crate::time::Duration;
use wince_sys::coredll::Sleep;

pub fn sleep(duration: Duration) {
    let mut millis = duration.as_millis();

    if duration.subsec_nanos() % 1_000_000 != 0 {
        millis += 1;
    }

    const MAX_SLEEP: u128 = u32::MAX as u128 - 1;

    while millis > MAX_SLEEP {
        unsafe { Sleep(MAX_SLEEP as u32) };
        millis -= MAX_SLEEP;
    }

    if millis != 0 {
        unsafe { Sleep(millis as u32) };
    }
}

pub fn yield_now() {
    unsafe { Sleep(0) };
}
