//! Local snapshot for the single configured target. Only tests have an event source.

use peerunlock_protocol::Status;

#[derive(Clone)]
pub(super) enum Backend {
    Unconfigured,
    #[cfg(test)]
    Simulated(std::sync::Arc<std::sync::Mutex<Simulation>>),
}

impl Backend {
    pub(super) fn status(&self) -> Status {
        match self {
            Self::Unconfigured => Status::Unavailable,
            #[cfg(test)]
            Self::Simulated(source) => source
                .lock()
                .map(|s| s.current)
                .unwrap_or(Status::Unavailable),
        }
    }
}

#[cfg(test)]
pub(super) struct Simulation {
    // The fixture assigns a fresh namespace for each simulated daemon lifetime.
    namespace: [u8; 8],
    generation: u64,
    current: Status,
}

#[cfg(test)]
impl Simulation {
    pub(super) fn new(namespace: [u8; 8]) -> Self {
        Self {
            namespace,
            generation: 0,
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
