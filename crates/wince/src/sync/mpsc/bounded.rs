use super::*;

pub fn sync_channel<T>(capacity: usize) -> (SyncSender<T>, Receiver<T>) {
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            queue: VecDeque::new(),
            senders: 1,
            receiver: true,
            capacity: Some(capacity),
            waiting_receiver: false,
            handoff: None,
            handoff_ack: false,
            handoff_busy: false,
        }),
        ready: Condvar::new(),
        space: Condvar::new(),
    });

    (
        SyncSender {
            shared: shared.clone(),
        },
        Receiver {
            shared,
            marker: PhantomData,
        },
    )
}

impl<T> SyncSender<T> {
    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        let mut state = self.shared.state.lock().unwrap();

        if state.capacity == Some(0) {
            drop(state);
            return self.send_rendezvous(value);
        }

        loop {
            if !state.receiver {
                return Err(SendError(value));
            }

            if state.queue.len() < state.capacity.unwrap() {
                state.queue.push_back(value);
                self.shared.ready.notify_one().unwrap();
                return Ok(());
            }

            state = self.shared.space.wait(state).unwrap();
        }
    }

    pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        let mut state = self.shared.state.lock().unwrap();

        if state.capacity == Some(0) {
            drop(state);
            return self.try_send_rendezvous(value);
        }

        if !state.receiver {
            return Err(TrySendError::Disconnected(value));
        }

        if state.queue.len() >= state.capacity.unwrap() {
            return Err(TrySendError::Full(value));
        }

        state.queue.push_back(value);
        self.shared.ready.notify_one().unwrap();

        Ok(())
    }
}

impl<T> Clone for SyncSender<T> {
    fn clone(&self) -> Self {
        let mut state = self.shared.state.lock().unwrap();
        state.senders = state.senders.checked_add(1).unwrap();

        Self {
            shared: self.shared.clone(),
        }
    }
}

impl<T> Drop for SyncSender<T> {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.senders -= 1;

        if state.senders == 0 {
            self.shared.ready.notify_all().unwrap();
        }
    }
}
