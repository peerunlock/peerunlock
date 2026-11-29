//! Local snapshot for the single configured target. Production and simulated handoffs both borrow the network frame.

use crate::systemd::Systemd;
use peerunlock_protocol::{Status, UnlockResult};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone)]
pub(super) enum Backend {
    Unconfigured,
    Systemd(Arc<Mutex<Systemd>>),
    #[cfg(test)]
    Simulated(Arc<Mutex<Simulation>>),
}

impl Backend {
    pub(super) fn status(&self) -> Status {
        match self {
            Self::Unconfigured => Status::Unavailable,
            Self::Systemd(source) => source
                .try_lock()
                .map(|mut s| s.status())
                .unwrap_or(Status::Unavailable),
            #[cfg(test)]
            Self::Simulated(source) => source
                .lock()
                .map(|s| {
                    if s.active {
                        Status::NotAwaiting
                    } else {
                        s.current
                    }
                })
                .unwrap_or(Status::Unavailable),
        }
    }

    // The secret is borrowed only for local acceptance. The returned value can
    // outlive the input frame and never owns a copy of the passphrase.
    pub(super) fn accept(&self, id: [u8; 16], passphrase: &[u8]) -> Submission {
        match self {
            Self::Systemd(source) => Systemd::accept(source, id, passphrase),
            Self::Unconfigured => {
                let _ = (id, passphrase);
                Submission::Immediate(UnlockResult::Unavailable)
            }
            #[cfg(test)]
            Self::Simulated(source) => {
                let Ok(mut state) = source.lock() else {
                    return Submission::Immediate(UnlockResult::Unavailable);
                };
                if state.active {
                    return Submission::Immediate(UnlockResult::Busy);
                }
                let rejection = match state.current {
                    Status::Unavailable => Some(UnlockResult::Unavailable),
                    Status::NotAwaiting => Some(UnlockResult::NoPending),
                    Status::Awaiting(current) if current != id => Some(UnlockResult::Stale),
                    Status::Awaiting(_) => None,
                };
                if let Some(reason) = rejection {
                    return Submission::Immediate(reason);
                }
                state.active = true;
                state.accepted += 1;
                let outcome = if passphrase == DISPOSABLE {
                    UnlockResult::Unlocked
                } else {
                    UnlockResult::Incorrect
                };
                Submission::Active(Attempt {
                    source: source.clone(),
                    id,
                    outcome: state.next_result.take().unwrap_or(outcome),
                    release: state.release.take(),
                    finished: false,
                })
            }
        }
    }
}

pub(super) enum Submission {
    Immediate(UnlockResult),
    Observe(Arc<Mutex<Systemd>>, [u8; 16]),
    #[cfg(test)]
    Active(Attempt),
}

impl Submission {
    pub(super) fn deadline(&self) -> Duration {
        #[cfg(test)]
        if matches!(self, Self::Active(_)) {
            return Duration::from_secs(2);
        }
        peerunlock_core::network::OBSERVATION
    }

    pub(super) async fn result(self) -> UnlockResult {
        match self {
            Self::Immediate(result) => result,
            Self::Observe(source, id) => Systemd::observe(source, id).await,
            #[cfg(test)]
            Self::Active(mut attempt) => {
                if let Some(release) = attempt.release.take()
                    && release.await.is_err()
                {
                    return UnlockResult::Unknown;
                }
                let Ok(mut state) = attempt.source.lock() else {
                    return UnlockResult::Unknown;
                };
                // A local event while waiting defeats attribution. Preserve the new state.
                let result = if state.current == Status::Awaiting(attempt.id) {
                    match attempt.outcome {
                        UnlockResult::Unlocked => state.withdraw(),
                        UnlockResult::Incorrect => state.replace(),
                        _ => state.fail(),
                    }
                    attempt.outcome
                } else {
                    UnlockResult::Unknown
                };
                state.active = false;
                attempt.finished = true;
                result
            }
        }
    }
}

#[cfg(test)]
pub(super) const DISPOSABLE: &[u8] = b"fixture-only passphrase";

#[cfg(test)]
pub(super) struct Attempt {
    source: Arc<Mutex<Simulation>>,
    id: [u8; 16],
    outcome: UnlockResult,
    release: Option<tokio::sync::oneshot::Receiver<()>>,
    finished: bool,
}

#[cfg(test)]
impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.finished
            && let Ok(mut state) = self.source.lock()
        {
            state.active = false;
            if state.current == Status::Awaiting(self.id) {
                state.fail();
            }
        }
    }
}

#[cfg(test)]
pub(super) struct Simulation {
    // The fixture assigns a fresh namespace for each simulated daemon lifetime.
    namespace: [u8; 8],
    generation: u64,
    current: Status,
    active: bool,
    pub(super) accepted: usize,
    pub(super) next_result: Option<UnlockResult>,
    pub(super) release: Option<tokio::sync::oneshot::Receiver<()>>,
}

#[cfg(test)]
impl Simulation {
    pub(super) fn new(namespace: [u8; 8]) -> Self {
        Self {
            namespace,
            generation: 0,
            active: false,
            accepted: 0,
            next_result: None,
            release: None,
            current: Status::NotAwaiting,
        }
    }

    pub(super) fn replace(&mut self) {
        self.generation = self.generation.checked_add(1).expect("fixture exhausted");
        let mut id = [0; 16];
        id[..8].copy_from_slice(&self.namespace);
        id[8..].copy_from_slice(&self.generation.to_be_bytes());
        self.current = Status::Awaiting(id);
    }

    pub(super) fn withdraw(&mut self) {
        self.current = Status::NotAwaiting;
    }

    pub(super) fn fail(&mut self) {
        self.current = Status::Unavailable;
    }
}
