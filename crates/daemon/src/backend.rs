//! Local snapshot for the single configured target. Acceptance borrows the network frame.

use crate::systemd::Systemd;
use peerunlock_protocol::{Status, UnlockResult};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::OwnedSemaphorePermit;

#[cfg(test)]
pub(super) mod simulator;

#[derive(Clone)]
pub(super) enum Backend {
    Unconfigured,
    Systemd(Arc<Mutex<Systemd>>),
    #[cfg(test)]
    Simulated(Arc<Mutex<simulator::Simulation>>),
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
            Self::Simulated(source) => source.lock().unwrap().status,
        }
    }

    // The secret is borrowed only for local acceptance. The returned value can
    // outlive the input frame and never owns a copy of the passphrase.
    pub(super) fn accept(&self, id: [u8; 16], passphrase: &[u8]) -> Submission {
        match self {
            Self::Systemd(source) => Systemd::accept(source, id, passphrase),
            Self::Unconfigured => Submission::Immediate(UnlockResult::Unavailable),
            #[cfg(test)]
            Self::Simulated(source) => source.lock().unwrap().accept(id),
        }
    }
}

pub(super) enum Submission {
    Immediate(UnlockResult),
    Observe(Arc<Mutex<Systemd>>, OwnedSemaphorePermit),
    #[cfg(test)]
    Simulated(simulator::Observation),
}

impl Submission {
    pub(super) fn deadline(&self) -> Duration {
        #[cfg(test)]
        if matches!(self, Self::Simulated(_)) {
            return Duration::from_secs(2);
        }
        peerunlock_core::network::OBSERVATION
    }

    pub(super) async fn result(self) -> UnlockResult {
        match self {
            Self::Immediate(result) => result,
            Self::Observe(source, transaction) => Systemd::observe(source, transaction).await,
            #[cfg(test)]
            Self::Simulated(observation) => observation.result().await,
        }
    }
}
