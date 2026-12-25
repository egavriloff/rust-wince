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
