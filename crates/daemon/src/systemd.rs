//! Linux system-wide password agent for one locally configured LUKS2 target.
mod request;
mod target;

use crate::backend::Submission;
use peerunlock_core::network::LOCAL_SUBMISSION;
use peerunlock_protocol::{Status, UnlockResult};
use request::{Discovery, Identity, Origin, Request, process_gone};
use rustix::{
    fs::{Mode, OFlags, open},
    rand::{GetRandomFlags, getrandom},
};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use target::Target;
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

// Only the last consumed local request is needed. Record BEFORE send, even
// when delivery subsequently fails. Keep across daemon lifetimes within a boot.
#[derive(Clone, Copy)]
struct Consumed {
    ask: u64,
    socket: u64,
    origin: Origin,
}

impl Consumed {
    fn blocks(self, next: &Identity, proc_root: &Path) -> bool {
        self.ask == next.ask
            || self.socket == next.socket
            || (self.origin != next.origin && !process_gone(proc_root, self.origin))
    }

    fn bytes(self) -> [u8; 28] {
        let mut bytes = [0; 28];
        bytes[..8].copy_from_slice(&self.ask.to_be_bytes());
        bytes[8..16].copy_from_slice(&self.socket.to_be_bytes());
        bytes[16..20].copy_from_slice(&self.origin.pid.to_be_bytes());
        bytes[20..].copy_from_slice(&self.origin.start.to_be_bytes());
        bytes
    }

    fn load(f: &File) -> io::Result<Option<Self>> {
        match f.metadata()?.len() {
            0 => Ok(None),
            28 => {
                let mut bytes = [0; 28];
                f.read_exact_at(&mut bytes, 0)?;
                let origin = Origin {
                    pid: u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
                    start: u64::from_be_bytes(bytes[20..].try_into().unwrap()),
                };
                ensure(origin.pid > 1)?;
                Ok(Some(Self {
                    ask: u64::from_be_bytes(bytes[..8].try_into().unwrap()),
                    socket: u64::from_be_bytes(bytes[8..16].try_into().unwrap()),
                    origin,
                }))
            }
            _ => Err(invalid()),
        }
    }
}

enum Snapshot {
    Mapped,
    Absent,
    Pending(Request),
}

struct Tracker {
    record: File,
    consumed: Option<Consumed>,
    pending: Option<([u8; 16], Request)>,
    last_attempt: Option<[u8; 16]>,
    broken: bool,
}

impl Tracker {
    fn open(path: &Path, owner: u32) -> io::Result<Self> {
        let record = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .mode(0o600)
            .open(path)?;
        let m = record.metadata()?;
        ensure(m.is_file() && m.nlink() == 1 && m.uid() == owner && m.mode() & 0o7777 == 0o600)?;
        record.try_lock().map_err(io::Error::from)?;
        Ok(Self {
            consumed: Consumed::load(&record)?,
            record,
            pending: None,
            last_attempt: None,
            broken: false,
        })
    }

    fn refresh(&mut self, snapshot: io::Result<Snapshot>, proc_root: &Path) -> io::Result<Status> {
        let previous = self.pending.take();
        ensure(!self.broken)?;
        let Snapshot::Pending(request) = snapshot? else {
            return Ok(Status::NotAwaiting);
        };
        if self
            .consumed
            .is_some_and(|old| old.blocks(&request.identity, proc_root))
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
    ) -> Result<(), UnlockResult> {
        let mapped = matches!(snapshot, Ok(Snapshot::Mapped));
        let result = match self.refresh(snapshot, proc_root) {
            Ok(Status::Awaiting(current)) if current != id => UnlockResult::Stale,
            Ok(Status::Awaiting(_)) if passphrase.contains(&0) => {
                UnlockResult::UnsupportedPassphrase
            }
            Ok(Status::Awaiting(_)) => {
                if self.submit(id, passphrase, deadline, recheck).is_ok() {
                    return Ok(());
                }
                UnlockResult::Unavailable
            }
            Ok(Status::NotAwaiting) if !mapped && self.consumed.is_some() => UnlockResult::Busy,
            Ok(Status::NotAwaiting) => UnlockResult::NoPending,
            _ => UnlockResult::Unavailable,
        };
        Err(result)
    }

    fn submit(
        &mut self,
        id: [u8; 16],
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
        self.record.write_all_at(&used.bytes(), 0)?;
        self.consumed = Some(used);
        self.last_attempt = Some(id);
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
        id: [u8; 16],
        snapshot: io::Result<Snapshot>,
        proc_root: &Path,
    ) -> Option<UnlockResult> {
        if self.last_attempt != Some(id) {
            return Some(UnlockResult::Unknown);
        }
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
        let Ok(mut locked) = source.try_lock() else {
            return Submission::Immediate(UnlockResult::Busy);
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
            Ok(()) => Submission::Observe(source.clone(), id),
            Err(result) => Submission::Immediate(result),
        }
    }

    pub async fn observe(source: Arc<Mutex<Self>>, id: [u8; 16]) -> UnlockResult {
        loop {
            if let Ok(mut locked) = source.try_lock() {
                let snapshot = Self::snapshot(&locked.target, Instant::now() + LOCAL_SUBMISSION);
                if let Some(result) = locked.state.observation(id, snapshot, Path::new("/proc")) {
                    return result;
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

#[cfg(test)]
mod tests;
