use super::{Condvar, Mutex};

/// Reusable rendezvous. Native wait or notification failure aborts the process.
pub struct Barrier {
    participants: usize,
    state: Mutex<State>,
    changed: Condvar,
}
struct State {
    arrived: usize,
    generation: usize,
}

#[derive(Debug)]
pub struct BarrierWaitResult(bool);
impl BarrierWaitResult {
    pub fn is_leader(&self) -> bool {
        self.0
    }
}

impl Barrier {
    pub const fn new(n: usize) -> Self {
        Self {
            participants: n,
            state: Mutex::new(State {
                arrived: 0,
                generation: 0,
            }),
            changed: Condvar::new(),
        }
    }
    pub fn wait(&self) -> BarrierWaitResult {
        let mut state = self.state.lock().unwrap();
        let generation = state.generation;
        state.arrived += 1;
        if state.arrived >= self.participants {
            state.arrived = 0;
            state.generation = generation.wrapping_add(1);
            self.changed.notify_all().unwrap();
            BarrierWaitResult(true)
        } else {
            drop(
                self.changed
                    .wait_while(state, |s| s.generation == generation)
                    .unwrap(),
            );
            BarrierWaitResult(false)
        }
    }
}
