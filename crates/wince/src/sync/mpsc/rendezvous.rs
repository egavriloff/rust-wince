use super::*;

impl<T> SyncSender<T> {
    pub(super) fn send_rendezvous(&self, value: T) -> Result<(), SendError<T>> {
        let mut state = self.shared.state.lock().unwrap();

        while state.receiver && (state.handoff_busy || state.handoff.is_some()) {
            state = self.shared.space.wait(state).unwrap();
        }

        if !state.receiver {
            return Err(SendError(value));
        }

        state.handoff_busy = true;
        state.handoff_ack = false;
        state.handoff = Some(value);

        self.shared.ready.notify_one().unwrap();

        while state.receiver && !state.handoff_ack {
            state = self.shared.space.wait(state).unwrap();
        }

        let result = if state.handoff_ack {
            Ok(())
        } else {
            Err(SendError(state.handoff.take().unwrap()))
        };

        state.handoff_busy = false;
        state.handoff_ack = false;

        self.shared.space.notify_all().unwrap();

        result
    }

    pub(super) fn try_send_rendezvous(&self, value: T) -> Result<(), TrySendError<T>> {
        let mut state = self.shared.state.lock().unwrap();

        if !state.receiver {
            return Err(TrySendError::Disconnected(value));
        }

        if !state.waiting_receiver || state.handoff_busy || state.handoff.is_some() {
            return Err(TrySendError::Full(value));
        }

        state.handoff = Some(value);

        self.shared.ready.notify_one().unwrap();

        Ok(())
    }
}
