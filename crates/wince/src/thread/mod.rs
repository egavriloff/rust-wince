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

mod local;
pub use local::{AccessError, LocalKey};
pub use spawn::{Builder, Scope, ScopedJoinHandle, scope};

use crate::sync::{Arc, Condvar, Mutex};
use alloc::string::String;
use core::sync::atomic::{AtomicUsize, Ordering};

/// Process-unique Rust identity, independent of CE handle reuse.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ThreadId(usize);

#[derive(Clone)]
pub struct Thread(Arc<Inner>);
struct Inner {
    id: ThreadId,
    name: Option<String>,
    token: Mutex<bool>,
    wake: Condvar,
}
impl Thread {
    fn new(name: Option<String>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .expect("Thread IDs exhausted");
        Self(Arc::new(Inner {
            id: ThreadId(id),
            name,
            token: Mutex::new(false),
            wake: Condvar::new(),
        }))
    }
    pub fn id(&self) -> ThreadId {
        self.0.id
    }
    /// SDK metadata only. Unnamed and externally created threads return None.
    pub fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }

    /// Supply at most one token. The mutex publishes even coalesced unparks.
    pub fn unpark(&self) {
        let mut token = self.0.token.lock().unwrap();
        if !*token {
            *token = true;
            self.0.wake.notify_one().unwrap();
        }
    }
}
impl core::fmt::Debug for Thread {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Thread")
            .field("id", &self.id())
            .field("name", &self.name())
            .finish()
    }
}
pub fn current() -> Thread {
    local::current()
}

/// Consume a pending token or wait for unpark. Native failures panic.
pub fn park() {
    let t = current();
    let token = t.0.token.lock().unwrap();
    *t.0.wake.wait_while(token, |v| !*v).unwrap() = false;
}

/// A racing unpark either satisfies this wait or leaves the next token.
pub fn park_timeout(duration: Duration) {
    let t = current();
    let token = t.0.token.lock().unwrap();
    let (mut token, _) =
        t.0.wake
            .wait_timeout_while(token, duration, |v| !*v)
            .unwrap();
    *token = false;
}
