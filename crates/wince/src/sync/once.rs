use core::sync::atomic::{AtomicUsize, Ordering};

const INCOMPLETE: usize = 0;
const RUNNING: usize = 1;
const COMPLETE: usize = 2;

pub struct Once {
    state: AtomicUsize,
}

impl Once {
    pub const fn new() -> Self {
        Self {
            state: AtomicUsize::new(INCOMPLETE),
        }
    }

    pub fn is_completed(&self) -> bool {
        self.state.load(Ordering::Acquire) == COMPLETE
    }

    pub fn call_once<F>(&self, function: F)
    where
        F: FnOnce(),
    {
        loop {
            match self.state.load(Ordering::Acquire) {
                COMPLETE => return,
                INCOMPLETE => {
                    if self
                        .state
                        .compare_exchange(INCOMPLETE, RUNNING, Ordering::Acquire, Ordering::Relaxed)
                        .is_ok()
                    {
                        function();

                        self.state.store(COMPLETE, Ordering::Release);

                        return;
                    }
                }
                RUNNING => {
                    crate::thread::sleep(crate::time::Duration::from_millis(1));
                }
                _ => unreachable!(),
            }
        }
    }
}

impl Default for Once {
    fn default() -> Self {
        Self::new()
    }
}

/// Only the unpoisoned state can be observed under process-aborting panic.
#[derive(Debug)]
pub struct OnceState(());
impl OnceState {
    pub fn is_poisoned(&self) -> bool {
        false
    }
}
impl Once {
    pub fn call_once_force(&self, f: impl FnOnce(&OnceState)) {
        self.call_once(|| f(&OnceState(())))
    }

    /// Wait for another thread to complete initialization. Like call_once,
    /// this polls at millisecond granularity and cannot resolve recursion.
    pub fn wait(&self) {
        while !self.is_completed() {
            crate::thread::sleep(crate::time::Duration::from_millis(1));
        }
    }

    pub fn wait_force(&self) {
        self.wait()
    }
}
