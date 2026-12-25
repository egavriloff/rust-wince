use alloc::collections::VecDeque;
use core::cell::Cell;
use core::marker::PhantomData;

use super::{Arc, Condvar, Mutex};

mod error;

pub use error::{RecvError, RecvTimeoutError, SendError, TryRecvError, TrySendError};

struct State<T> {
    queue: VecDeque<T>,
    senders: usize,
    receiver: bool,
    capacity: Option<usize>,
    waiting_receiver: bool,
    handoff: Option<T>,
    handoff_ack: bool,
    handoff_busy: bool,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    ready: Condvar,
    space: Condvar,
}

pub struct Sender<T> {
    shared: Arc<Shared<T>>,
}

pub struct SyncSender<T> {
    shared: Arc<Shared<T>>,
}

pub struct Receiver<T> {
    shared: Arc<Shared<T>>,
    marker: PhantomData<Cell<()>>,
}

pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            queue: VecDeque::new(),
            senders: 1,
            receiver: true,
            capacity: None,
            waiting_receiver: false,
            handoff: None,
            handoff_ack: false,
            handoff_busy: false,
        }),
        ready: Condvar::new(),
        space: Condvar::new(),
    });

    (
        Sender {
            shared: shared.clone(),
        },
        Receiver {
            shared,
            marker: PhantomData,
        },
    )
}

impl<T> Sender<T> {
    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        let mut state = self.shared.state.lock().unwrap();

        if !state.receiver {
            return Err(SendError(value));
        }

        state.queue.push_back(value);
        self.shared.ready.notify_one().unwrap();

        Ok(())
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        let mut state = self.shared.state.lock().unwrap();

        state.senders = state.senders.checked_add(1).unwrap();

        Self {
            shared: self.shared.clone(),
        }
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();

        state.senders -= 1;

        if state.senders == 0 {
            self.shared.ready.notify_all().unwrap();
        }
    }
}

impl<T> Receiver<T> {
    fn take_message(&self, state: &mut State<T>) -> Option<T> {
        if state.capacity == Some(0) {
            let value = state.handoff.take()?;

            if state.handoff_busy {
                state.handoff_ack = true;
            }

            self.shared.space.notify_all().unwrap();

            Some(value)
        } else {
            let value = state.queue.pop_front()?;
            self.shared.space.notify_one().unwrap();
            Some(value)
        }
    }

    pub fn recv(&self) -> Result<T, RecvError> {
        let mut state = self.shared.state.lock().unwrap();

        loop {
            if let Some(value) = self.take_message(&mut state) {
                return Ok(value);
            }

            if state.senders == 0 {
                return Err(RecvError);
            }

            state.waiting_receiver = true;
            state = self.shared.ready.wait(state).unwrap();
            state.waiting_receiver = false;
        }
    }

    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let mut state = self.shared.state.lock().unwrap();

        if let Some(value) = self.take_message(&mut state) {
            return Ok(value);
        }

        if state.senders == 0 {
            Err(TryRecvError::Disconnected)
        } else {
            Err(TryRecvError::Empty)
        }
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        let queue = {
            let mut state = self.shared.state.lock().unwrap();

            state.receiver = false;
            self.shared.space.notify_all().unwrap();

            core::mem::take(&mut state.queue)
        };

        drop(queue);
    }
}

impl<T> Receiver<T> {
    pub fn recv_timeout(&self, timeout: crate::time::Duration) -> Result<T, RecvTimeoutError> {
        let start = crate::time::Instant::now();
        let mut state = self.shared.state.lock().unwrap();

        loop {
            if let Some(value) = self.take_message(&mut state) {
                return Ok(value);
            }

            if state.senders == 0 {
                return Err(RecvTimeoutError::Disconnected);
            }

            let remaining = timeout.saturating_sub(start.elapsed());

            if remaining.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }

            state.waiting_receiver = true;
            let (guard, _) = self.shared.ready.wait_timeout(state, remaining).unwrap();
            state = guard;
            state.waiting_receiver = false;
        }
    }

    pub fn recv_deadline(&self, deadline: crate::time::Instant) -> Result<T, RecvTimeoutError> {
        self.recv_timeout(deadline.saturating_duration_since(crate::time::Instant::now()))
    }

    pub fn iter(&self) -> Iter<'_, T> {
        Iter { receiver: self }
    }

    pub fn try_iter(&self) -> TryIter<'_, T> {
        TryIter { receiver: self }
    }
}

pub struct Iter<'a, T> {
    receiver: &'a Receiver<T>,
}

impl<T> Iterator for Iter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.receiver.recv().ok()
    }
}

pub struct TryIter<'a, T> {
    receiver: &'a Receiver<T>,
}

impl<T> Iterator for TryIter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.receiver.try_recv().ok()
    }
}

pub struct IntoIter<T> {
    receiver: Receiver<T>,
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.receiver.recv().ok()
    }
}

impl<T> IntoIterator for Receiver<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        IntoIter { receiver: self }
    }
}

impl<'a, T> IntoIterator for &'a Receiver<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

mod bounded;
pub use bounded::sync_channel;

mod rendezvous;
