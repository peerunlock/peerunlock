//! Linux system-wide password agent for one locally configured LUKS2 target.
mod request;
mod target;

use crate::backend::Submission;
use peerunlock_core::network::LOCAL_SUBMISSION;
use peerunlock_protocol::{Status, UnlockResult};
use request::{Discovery, Origin, Request, process_gone};
use rustix::{
    fs::{Mode, OFlags, open},
    rand::{GetRandomFlags, getrandom},
};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex, TryLockError},
    time::{Duration, Instant},
};
use target::Target;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zeroize::Zeroizing;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn ensure(ok: bool) -> io::Result<()> {
    if ok { Ok(()) } else { Err(invalid()) }
}
fn inode(m: &Metadata) -> (u64, u64) {
    (m.dev(), m.ino())
}
fn fd_path(file: &File) -> PathBuf {
    format!("/proc/self/fd/{}", file.as_raw_fd()).into()
}
fn pin(path: &Path) -> io::Result<File> {
    Ok(open(
        path,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?
    .into())
}
fn bounded(file: File, limit: u64) -> io::Result<String> {
    let mut data = String::new();
    file.take(limit + 1).read_to_string(&mut data)?;
    ensure(data.len() as u64 <= limit)?;
    Ok(data)
}

// Append only on the trusted per-boot tmpfs. Never overwrite a previous
// decision, including when the same publisher issues another request.
const HEADER: &[u8; 8] = b"PUHIST1\n";
const MAX_ATTEMPTS: usize = 128;
const ENTRY_SIZE: usize = 56;

#[derive(Clone, Copy)]
struct Consumed {
    ask: u64,
    socket: u64,
    origin: Origin,
}

impl Consumed {
    fn bytes(self) -> [u8; ENTRY_SIZE] {
        let mut bytes = [0; ENTRY_SIZE];
        bytes[..8].copy_from_slice(&self.ask.to_be_bytes());
        bytes[8..16].copy_from_slice(&self.socket.to_be_bytes());
        bytes[16..20].copy_from_slice(&self.origin.pid.to_be_bytes());
        bytes[20..28].copy_from_slice(&self.origin.start.to_be_bytes());
        for i in 0..28 {
            bytes[28 + i] = !bytes[i];
        }
        bytes
    }

    fn load(record: &File) -> io::Result<Vec<Self>> {
        let max_size = HEADER.len() + MAX_ATTEMPTS * ENTRY_SIZE;
        let mut data = Vec::new();
        record.take(max_size as u64 + 1).read_to_end(&mut data)?;
        ensure(data.len() <= max_size)?;
        let entries = data.strip_prefix(HEADER).ok_or_else(invalid)?;
        let (entries, partial) = entries.as_chunks::<ENTRY_SIZE>();
        ensure(partial.is_empty())?;
        let mut history = Vec::new();
        for entry in entries {
            ensure((0..28).all(|i| entry[i] == !entry[28 + i]))?;
            let origin = Origin {
                pid: u32::from_be_bytes(entry[16..20].try_into().unwrap()),
                start: u64::from_be_bytes(entry[20..28].try_into().unwrap()),
            };
            ensure((2..=i32::MAX as u32).contains(&origin.pid))?;
            let used = Self {
                ask: u64::from_be_bytes(entry[..8].try_into().unwrap()),
                socket: u64::from_be_bytes(entry[8..16].try_into().unwrap()),
                origin,
            };
            ensure(
                !history
                    .iter()
                    .any(|old: &Self| old.ask == used.ask || old.socket == used.socket),
            )?;
            history.push(used);
        }
        Ok(history)
    }
}

enum Snapshot {
    Mapped,
    Absent,
    Pending(Request),
}

struct Tracker {
    record: File,
    consumed: Vec<Consumed>,
    pending: Option<([u8; 16], Request)>,
    transaction: Arc<Semaphore>,
    broken: bool,
}

impl Tracker {
    fn open(path: &Path, owner: u32) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options
            .read(true)
            .append(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .mode(0o600);
        let (mut record, fresh) = match options.create_new(true).open(path) {
            Ok(file) => (file, true),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                (options.create_new(false).open(path)?, false)
            }
            Err(err) => return Err(err),
        };
        let m = record.metadata()?;
        ensure(m.is_file() && m.nlink() == 1 && m.uid() == owner && m.mode() & 0o7777 == 0o600)?;
        record.try_lock().map_err(io::Error::from)?;
        let consumed = if fresh {
            record.write_all(HEADER)?;
            Vec::new()
        } else {
            Consumed::load(&record)?
        };
        Ok(Self {
            consumed,
            record,
            pending: None,
            transaction: Arc::new(Semaphore::new(1)),
            broken: false,
        })
    }

    fn refresh(&mut self, snapshot: io::Result<Snapshot>, proc_root: &Path) -> io::Result<Status> {
        let previous = self.pending.take();
        ensure(!self.broken)?;
        let Snapshot::Pending(request) = snapshot? else {
            return Ok(Status::NotAwaiting);
        };
        ensure(self.consumed.len() < MAX_ATTEMPTS)?;
        let key = &request.identity;
        if self
            .consumed
            .iter()
            .any(|old| old.ask == key.ask || old.socket == key.socket)
            || self
                .consumed
                .last()
                .is_some_and(|old| old.origin != key.origin && !process_gone(proc_root, old.origin))
        {
            return Ok(Status::NotAwaiting);
        }
        let id = match previous {
            Some((id, old)) if old.identity == request.identity => id,
            _ => {
                let mut id = [0; 16];
                ensure(getrandom(&mut id[..], GetRandomFlags::NONBLOCK)? == id.len())?;
                id
            }
        };
        self.pending = Some((id, request));
        Ok(Status::Awaiting(id))
    }

    fn accept(
        &mut self,
        id: [u8; 16],
        passphrase: &[u8],
        deadline: Instant,
        snapshot: io::Result<Snapshot>,
        proc_root: &Path,
        recheck: impl FnOnce() -> io::Result<Snapshot>,
    ) -> Result<OwnedSemaphorePermit, UnlockResult> {
        match self.refresh(snapshot, proc_root) {
            Ok(Status::Awaiting(current)) if current != id => return Err(UnlockResult::Stale),
            Ok(Status::Awaiting(_)) if passphrase.contains(&0) => {
                return Err(UnlockResult::UnsupportedPassphrase);
            }
            Ok(Status::Awaiting(_)) => {}
            Ok(Status::NotAwaiting) => return Err(UnlockResult::NoPending),
            _ => return Err(UnlockResult::Unavailable),
        }
        let transaction = self
            .transaction
            .clone()
            .try_acquire_owned()
            .map_err(|_| UnlockResult::Busy)?;
        self.submit(passphrase, deadline, recheck)
            .map_err(|_| UnlockResult::Unavailable)?;
        Ok(transaction)
    }

    fn submit(
        &mut self,
        passphrase: &[u8],
        deadline: Instant,
        recheck: impl FnOnce() -> io::Result<Snapshot>,
    ) -> io::Result<()> {
        let (_, request) = self.pending.take().ok_or_else(invalid)?;
        let key = &request.identity;
        let used = Consumed {
            ask: key.ask,
            socket: key.socket,
            origin: key.origin,
        };
        self.broken = true;
        self.record.write_all(&used.bytes())?;
        self.consumed.push(used);
        self.broken = false;
        // Rescan after retiring the ID. Never substitute a newer request's peer.
        let Snapshot::Pending(current) = recheck()? else {
            return Err(invalid());
        };
        ensure(current.identity == request.identity)?;
        request.live()?;
        ensure(Instant::now() < deadline)?;
        let mut reply = Zeroizing::new(Vec::with_capacity(2 + passphrase.len()));
        reply.push(b'+');
        reply.extend_from_slice(passphrase);
        reply.push(0); // One NUL-terminated string, as in systemd-tty-ask-password-agent.
        ensure(request.peer.send(&reply)? == reply.len())
    }

    fn observation(
        &mut self,
        snapshot: io::Result<Snapshot>,
        proc_root: &Path,
    ) -> Option<UnlockResult> {
        let mapped = matches!(snapshot, Ok(Snapshot::Mapped));
        match self.refresh(snapshot, proc_root) {
            Ok(_) if mapped => Some(UnlockResult::ObservedUnlocked),
            Ok(Status::Awaiting(_)) => Some(UnlockResult::NewRequest),
            _ => None,
        }
    }
}

pub(super) struct Systemd {
    target: Target,
    state: Tracker,
}

fn trusted_dir(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    ensure(m.is_dir() && m.uid() == 0 && m.mode() & 0o022 == 0)
}

impl Systemd {
    pub fn open(uuid: &str, name: &str, exe: &Path) -> Result<Arc<Mutex<Self>>, &'static str> {
        if !rustix::process::getuid().is_root() || !rustix::process::geteuid().is_root() {
            return Err("systemd password-agent backend requires uid 0");
        }
        let target = Target::open(uuid, name, exe)?;
        trusted_dir(Path::new("/run")).map_err(|_| "unsafe runtime directory")?;
        trusted_dir(Path::new("/run/systemd")).map_err(|_| "unsafe systemd runtime directory")?;
        let state = Tracker::open(Path::new("/run/peerunlockd.attempt"), 0)
            .map_err(|_| "cannot lock or validate the per-boot attempt record")?;
        Ok(Arc::new(Mutex::new(Self { target, state })))
    }

    fn snapshot(target: &Target, deadline: Instant) -> io::Result<Snapshot> {
        if target.mapped()? {
            return Ok(Snapshot::Mapped);
        }
        let discovery = Discovery {
            dir: Path::new("/run/systemd/ask-password"),
            proc_root: Path::new("/proc"),
            owner: 0,
            id: &target.id,
            name: &target.name,
            source: &target.source,
            executable: &target.executable,
        };
        Ok(match discovery.scan(deadline)? {
            Some(r) => Snapshot::Pending(r),
            None => Snapshot::Absent,
        })
    }

    pub fn status(&mut self) -> Status {
        let snapshot = Self::snapshot(&self.target, Instant::now() + LOCAL_SUBMISSION);
        self.state
            .refresh(snapshot, Path::new("/proc"))
            .unwrap_or(Status::Unavailable)
    }

    pub fn accept(source: &Arc<Mutex<Self>>, id: [u8; 16], passphrase: &[u8]) -> Submission {
        let mut locked = match source.try_lock() {
            Ok(locked) => locked,
            Err(TryLockError::WouldBlock) => return Submission::Immediate(UnlockResult::Busy),
            Err(TryLockError::Poisoned(_)) => {
                return Submission::Immediate(UnlockResult::Unavailable);
            }
        };
        let Self { target, state } = &mut *locked;
        let deadline = Instant::now() + LOCAL_SUBMISSION;
        let snapshot = Self::snapshot(target, deadline);
        match state.accept(
            id,
            passphrase,
            deadline,
            snapshot,
            Path::new("/proc"),
            || Self::snapshot(target, deadline),
        ) {
            Ok(transaction) => Submission::Observe(source.clone(), transaction),
            Err(result) => Submission::Immediate(result),
        }
    }

    pub async fn observe(
        source: Arc<Mutex<Self>>,
        _transaction: OwnedSemaphorePermit,
    ) -> UnlockResult {
        loop {
            if let Ok(mut locked) = source.try_lock() {
                let snapshot = Self::snapshot(&locked.target, Instant::now() + LOCAL_SUBMISSION);
                if let Some(result) = locked.state.observation(snapshot, Path::new("/proc")) {
                    return result;
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

#[cfg(test)]
mod tests;
