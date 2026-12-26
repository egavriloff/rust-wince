//! CE synchronization. Lock and condition variable operations report I/O
//! errors. Panics terminate the process, so poison cannot be observed and
//! clearing it has no effect. Infallible waits panic on native failure.
//! One-time initialization polls at 1 ms intervals during contention.
//! Recursive initialization can deadlock.

mod condvar;
mod mutex;

pub use alloc::sync::{Arc, Weak};
pub use mutex::{Mutex, MutexGuard};

pub use condvar::{Condvar, WaitTimeoutResult};

mod rwlock;

pub use rwlock::{RwLock, RwLockReadGuard, RwLockWriteGuard};

mod once;

pub use once::Once;

mod once_lock;

pub use once_lock::OnceLock;

pub mod mpsc;

mod barrier;
mod lazy_lock;
pub use barrier::{Barrier, BarrierWaitResult};
pub use lazy_lock::LazyLock;
pub use once::OnceState;
