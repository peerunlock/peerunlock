//! Controls one network worker's observation without handling any passphrase bytes.
use super::Submission;
use peerunlock_protocol::{Status, UnlockResult};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

pub(crate) struct Simulation {
    pub(crate) status: Status,
    pub(crate) accepted: usize,
    transaction: Arc<Semaphore>,
    gate: Option<oneshot::Receiver<UnlockResult>>,
}

impl Simulation {
    pub(crate) fn with_status(status: Status) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            status,
            accepted: 0,
            transaction: Arc::new(Semaphore::new(1)),
            gate: None,
        }))
    }

    pub(crate) fn hold(&mut self) -> oneshot::Sender<UnlockResult> {
        let (release, gate) = oneshot::channel();
        self.gate = Some(gate);
        release
    }

    pub(super) fn accept(&mut self, id: [u8; 16]) -> Submission {
        match self.status {
            Status::Unavailable => return Submission::Immediate(UnlockResult::Unavailable),
            Status::NotAwaiting => return Submission::Immediate(UnlockResult::NoPending),
            Status::Awaiting(current) if current != id => {
                return Submission::Immediate(UnlockResult::Stale);
            }
            Status::Awaiting(_) => (),
        }
        let Ok(permit) = self.transaction.clone().try_acquire_owned() else {
            return Submission::Immediate(UnlockResult::Busy);
        };
        self.status = Status::NotAwaiting;
        self.accepted += 1;
        Submission::Simulated(Observation {
            _permit: permit,
            gate: self.gate.take(),
        })
    }
}

pub(crate) struct Observation {
    _permit: OwnedSemaphorePermit,
    gate: Option<oneshot::Receiver<UnlockResult>>,
}

impl Observation {
    pub(super) async fn result(self) -> UnlockResult {
        match self.gate {
            Some(gate) => gate.await.unwrap_or(UnlockResult::Unknown),
            None => UnlockResult::ObservedUnlocked,
        }
    }
}
