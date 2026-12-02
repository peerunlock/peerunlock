use super::*;
use std::os::unix::{
    fs::{PermissionsExt, symlink},
    net::UnixDatagram,
};

const SOURCE: &str = "/dev/disk/by-uuid/01234567-89ab-cdef-0123-456789abcdef";
const ID: &str = "cryptsetup:/dev/disk/by-uuid/01234567-89ab-cdef-0123-456789abcdef";
const SAMPLE: &[u8] = b"fixture \t\xff ";

struct Fixture {
    temp: tempfile::TempDir,
    ask: PathBuf,
    proc: PathBuf,
    exe: File,
    owner: u32,
}
fn mode(path: &Path, bits: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(bits)).unwrap();
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let ask = temp.path().join("ask");
        let proc = temp.path().join("proc");
        fs::create_dir(&ask).unwrap();
        fs::create_dir_all(proc.join("47/fd")).unwrap();
        fs::create_dir_all(proc.join("47/net")).unwrap();
        let exe = File::create(temp.path().join("binary")).unwrap();
        symlink(temp.path().join("binary"), proc.join("47/exe")).unwrap();
        fs::write(
            proc.join("47/stat"),
            format!("47 (a ) name) S {} 1234\n", "0 ".repeat(18)),
        )
        .unwrap();
        fs::write(
            proc.join("47/cmdline"),
            format!("exe\0attach\0vault\0{SOURCE}\0none\0luks,password-cache=no\0"),
        )
        .unwrap();
        let owner = rustix::process::geteuid().as_raw();
        fs::write(
            proc.join("47/status"),
            format!("Uid:\t{owner}\t{owner}\t{owner}\t{owner}\n"),
        )
        .unwrap();
        Self {
            temp,
            ask,
            proc,
            exe,
            owner,
        }
    }
    fn discovery(&self) -> Discovery<'_> {
        Discovery {
            dir: &self.ask,
            proc_root: &self.proc,
            owner: self.owner,
            id: ID,
            name: "vault",
            source: Path::new(SOURCE),
            executable: &self.exe,
        }
    }
    fn make(&self, n: u32) -> UnixDatagram {
        let sock = PathBuf::from(format!("{}//sck.{n:x}", self.ask.display()));
        let peer = UnixDatagram::bind(&sock).unwrap();
        peer.set_nonblocking(true).unwrap();
        mode(&sock, 0o600);
        use std::io::Write;
        let ino = rustix::fs::fstat(&peer).unwrap().st_ino;
        writeln!(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.proc.join("47/net/unix"))
                .unwrap(),
            "0000000000000000: 00000002 00000000 00000000 0002 01 {ino} {}",
            sock.display()
        )
        .unwrap();
        symlink(
            format!("socket:[{ino}]"),
            self.proc.join(format!("47/fd/{}", n + 100)),
        )
        .unwrap();
        let ask = self.ask.join(format!("ask.{n}"));
        fs::write(&ask,format!("[Ask]\nPID=47\nSocket={}\nNotAfter=0\nAcceptCached=1\nMessage=localized\nFutureField=1\nId={ID}\n",sock.display())).unwrap();
        symlink(&ask, self.proc.join(format!("47/fd/{n}"))).unwrap();
        peer
    }
    fn scan(&self) -> io::Result<Snapshot> {
        Ok(
            match self.discovery().scan(Instant::now() + LOCAL_SUBMISSION)? {
                Some(req) => Snapshot::Pending(req),
                None => Snapshot::Absent,
            },
        )
    }
    fn tracker(&self) -> Tracker {
        Tracker::open(&self.temp.path().join("record"), self.owner).unwrap()
    }
    fn history(&self) -> Vec<u8> {
        fs::read(self.temp.path().join("record")).unwrap()
    }
    fn pending(&self, t: &mut Tracker) -> [u8; 16] {
        let Status::Awaiting(id) = t.refresh(self.scan(), &self.proc).unwrap() else {
            panic!("expected pending request")
        };
        id
    }
    fn accept(
        &self,
        t: &mut Tracker,
        id: [u8; 16],
        pass: &[u8],
    ) -> Result<OwnedSemaphorePermit, UnlockResult> {
        t.accept(
            id,
            pass,
            Instant::now() + LOCAL_SUBMISSION,
            self.scan(),
            &self.proc,
            || self.scan(),
        )
    }
}

fn empty(socket: &UnixDatagram) {
    assert_eq!(
        socket.recv(&mut [0; 256]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}

#[test]
fn strict_fields_bounded_files_and_unrelated_requests() {
    let f = Fixture::new();
    let _socket = f.make(11);
    let file = f.ask.join("ask.11");
    let orig = fs::read_to_string(&file).unwrap();
    assert!(matches!(f.scan(), Ok(Snapshot::Pending(_))));
    for altered in [
        orig.replace(ID, "cryptsetup:/dev/unrelated"),
        orig.replace(ID, "service:other"),
        orig.replace("NotAfter=0", "NotAfter=1"),
        orig.replace(&format!("Id={ID}"), "Message=no id"),
    ] {
        fs::write(&file, altered).unwrap();
        assert!(matches!(f.scan(), Ok(Snapshot::Absent)));
    }
    for altered in [
        orig.replace("PID=47", "PID=+47"),
        orig.replace("NotAfter=0", "NotAfter=-1"),
        orig.replace("PID=47", "PID=0"),
        orig.replace("PID=47", "PID=999999999999"),
        orig.replace("PID=47\n", ""),
        orig.replace("NotAfter=0\n", ""),
        orig.replace("sck.b", "sub/../sck.b"),
        orig.replace("sck.b", "../sck.b"),
        orig.replace("sck.b", "sck.b/"),
        orig.replace("sck.b", "sck.z"),
        orig.replace("AcceptCached=1", "AcceptCached=maybe"),
        orig.replace("PID=47", " PID=47"),
        orig.replace("Message=", "[Ask]\nMessage="),
        format!("{orig}{}", "x=y\n".repeat(70)),
        format!("{orig}Key={}", "a".repeat(2049)),
        format!("{orig}{}", "a".repeat(9000)),
    ] {
        fs::write(&file, altered).unwrap();
        assert!(f.scan().is_err());
    }
    for field in ["PID", "Socket", "Id", "NotAfter", "AcceptCached"] {
        let line = orig
            .lines()
            .find(|l| l.starts_with(&format!("{field}=")))
            .unwrap();
        fs::write(&file, format!("{orig}{line}\n")).unwrap();
        assert!(f.scan().is_err());
    }
    fs::write(&file, orig).unwrap();
    let _other = f.make(12);
    assert!(f.scan().is_err());
    fs::remove_file(f.ask.join("ask.12")).unwrap();
    for i in 0..256 {
        File::create(f.ask.join(format!("unrelated{i}"))).unwrap();
    }
    assert!(f.scan().is_err());
}

#[test]
fn publisher_process_permissions_and_file_types() {
    let f = Fixture::new();
    let _socket = f.make(1);
    let path = f.ask.join("ask.1");
    let sock = f.ask.join("sck.1");
    for (p, bad, good) in [
        (&path, 0o666, 0o644),
        (&sock, 0o660, 0o600),
        (&f.ask, 0o777, 0o755),
    ] {
        mode(p, bad);
        assert!(f.scan().is_err());
        mode(p, good);
    }
    let mut wrong_owner = f.discovery();
    wrong_owner.owner = f.owner.wrapping_add(1);
    assert!(wrong_owner.scan(Instant::now() + LOCAL_SUBMISSION).is_err());
    for p in [&path, &sock, &f.ask] {
        let saved = p.with_extension("saved");
        fs::rename(p, &saved).unwrap();
        symlink(&saved, p).unwrap();
        assert!(f.scan().is_err());
        fs::remove_file(p).unwrap();
        fs::rename(saved, p).unwrap();
    }
    fs::rename(&sock, sock.with_extension("old")).unwrap();
    File::create(&sock).unwrap();
    assert!(f.scan().is_err());
    fs::rename(sock.with_extension("old"), &sock).unwrap();
    let socket_fd = f.proc.join("47/fd/101");
    let old = fs::read_link(&socket_fd).unwrap();
    fs::remove_file(&socket_fd).unwrap();
    symlink("socket:[1]", &socket_fd).unwrap();
    assert!(f.scan().is_err());
    fs::remove_file(&socket_fd).unwrap();
    symlink(old, &socket_fd).unwrap();
    let cmd = f.proc.join("47/cmdline");
    let orig = fs::read_to_string(&cmd).unwrap();
    for (a, b) in [
        ("vault", "another"),
        ("attach", "detach"),
        (SOURCE, "/dev/vda"),
        ("none", "/file"),
        ("password-cache=no", "password-cache=no,password-cache=yes"),
        ("luks", "plain"),
        ("luks", "header=/run/header"),
        ("luks", "tpm2-device=auto"),
        ("luks", "fido2-device=auto"),
        ("luks", "verify"),
        ("luks", "try-empty-password=true"),
        ("luks", "discard,discard"),
        ("luks", "discard,"),
        ("luks", "tries=1000"),
        ("luks", "timeout=infinity"),
    ] {
        fs::write(&cmd, orig.replace(a, b)).unwrap();
        assert!(f.scan().is_err());
    }
    for opt in [
        "",
        "discard",
        "discard,no-read-workqueue,no-write-workqueue",
        "x-initrd.attach,password-cache=no,tries=3,timeout=30s,discard,no-read-workqueue,no-write-workqueue",
        "luks",
        "luks,password-cache=yes",
        "luks,password-cache=read-only",
        "luks,tries=3,password-cache=no",
    ] {
        // v262.2 generates all six argv entries, including the key placeholder
        // from NixOS crypttab and the final (possibly empty) options argument.
        fs::write(
            &cmd,
            format!("systemd-cryptsetup\0attach\0vault\0{SOURCE}\0-\0{opt}\0"),
        )
        .unwrap();
        assert!(matches!(f.scan(), Ok(Snapshot::Pending(_))));
    }
    fs::remove_file(f.proc.join("47/fd/1")).unwrap();
    assert!(f.scan().is_err());
    symlink(&path, f.proc.join("47/fd/1")).unwrap();
    fs::remove_file(f.proc.join("47/exe")).unwrap();
    symlink(&cmd, f.proc.join("47/exe")).unwrap();
    assert!(f.scan().is_err());
    fs::remove_dir_all(f.proc.join("47")).unwrap();
    assert!(f.scan().is_err());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(f.scan().is_err());
}

#[test]
fn retirement_survives_disconnect_timeout_and_restart() {
    let f = Fixture::new();
    let peer = f.make(1);
    let mut t = f.tracker();
    assert!(Tracker::open(&f.temp.path().join("record"), f.owner).is_err());
    let initial = f.pending(&mut t);
    drop(t);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    assert_ne!(id, initial);
    assert_eq!(id, f.pending(&mut t));
    assert_eq!(
        f.accept(&mut t, initial, SAMPLE).unwrap_err(),
        UnlockResult::Stale
    );
    empty(&peer);
    assert_eq!(f.history(), HEADER);
    for pass in [&b"a\0b"[..], b"a\0"] {
        assert_eq!(
            f.accept(&mut t, id, pass).unwrap_err(),
            UnlockResult::UnsupportedPassphrase
        );
        empty(&peer);
        assert_eq!(id, f.pending(&mut t));
    }
    let transaction = f.accept(&mut t, id, SAMPLE).unwrap();
    let mut buf = [0; 256];
    let n = peer.recv(&mut buf).unwrap();
    assert!(buf[..n] == [b"+", SAMPLE, b"\0"].concat());
    let retired = f.history();
    assert_eq!(retired.len(), HEADER.len() + ENTRY_SIZE);
    // Observation can continue while the consumed publication remains visible.
    for snapshot in [f.scan(), Ok(Snapshot::Absent), Err(invalid())] {
        assert!(t.observation(snapshot, &f.proc).is_none());
        assert_eq!(
            f.accept(&mut t, id, SAMPLE).unwrap_err(),
            UnlockResult::NoPending
        );
        empty(&peer);
    }
    // Same evidence whether our datagram or the console agent won.
    assert_eq!(
        t.observation(Ok(Snapshot::Mapped), &f.proc),
        Some(UnlockResult::ObservedUnlocked)
    );
    drop(transaction);
    assert_eq!(
        t.accept(
            id,
            SAMPLE,
            Instant::now(),
            Ok(Snapshot::Mapped),
            &f.proc,
            || panic!("unexpected handoff")
        )
        .unwrap_err(),
        UnlockResult::NoPending
    );
    empty(&peer);
    assert_eq!(f.history(), retired);
    drop(t);
    let mut t = f.tracker();
    assert_eq!(t.refresh(f.scan(), &f.proc).unwrap(), Status::NotAwaiting);
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    empty(&peer);
    fs::remove_file(f.ask.join("ask.1")).unwrap();
    let second = f.make(2);
    let new_id = f.pending(&mut t);
    assert_ne!(new_id, id);
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::Stale
    );
    assert_eq!(f.pending(&mut t), new_id);
    empty(&peer);
    empty(&second);
    assert_eq!(f.history(), retired);
}

#[test]
fn withdrawn_requests_with_unrelated_retirement_history() {
    let f = Fixture::new();
    let mut t = f.tracker();
    assert_eq!(
        f.accept(&mut t, [0; 16], SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    assert_eq!(f.history(), HEADER);
    let first = f.make(1);
    let id = f.pending(&mut t);
    // The publication disappears during the final check, after the append.
    assert_eq!(
        t.accept(
            id,
            SAMPLE,
            Instant::now() + LOCAL_SUBMISSION,
            f.scan(),
            &f.proc,
            || {
                fs::rename(f.ask.join("ask.1"), f.temp.path().join("withdrawn"))?;
                f.scan()
            }
        )
        .unwrap_err(),
        UnlockResult::Unavailable
    );
    let retired = f.history();
    assert_eq!(retired.len(), HEADER.len() + ENTRY_SIZE);
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    let second = f.make(2);
    let next = f.pending(&mut t);
    fs::remove_file(f.ask.join("ask.2")).unwrap();
    fs::remove_dir_all(f.proc.join("47")).unwrap();
    // The only history is for the first publication. The second was withdrawn unused.
    assert_eq!(
        f.accept(&mut t, next, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    drop(t);
    assert_eq!(
        f.accept(&mut f.tracker(), next, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    empty(&first);
    empty(&second);
    assert_eq!(f.history(), retired);
}

#[test]
fn replacement_before_send_does_not_redirect() {
    let f = Fixture::new();
    let original = f.make(1);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    let mut replacement = None;
    let status = t.accept(
        id,
        SAMPLE,
        Instant::now() + LOCAL_SUBMISSION,
        f.scan(),
        &f.proc,
        || {
            fs::remove_file(f.ask.join("ask.1"))?;
            replacement = Some(f.make(2));
            f.scan()
        },
    );
    assert_eq!(status.unwrap_err(), UnlockResult::Unavailable);
    empty(&original);
    let replacement = replacement.unwrap();
    empty(&replacement);
    let next = f.pending(&mut t);
    fs::write(
        f.proc.join("47/stat"),
        format!("47 (exe) S {} 1235", "0 ".repeat(18)),
    )
    .unwrap();
    let fresh = f.pending(&mut t);
    assert_ne!(next, fresh);
    // The failed final check spent only the first publication and released its permit.
    drop(f.accept(&mut t, fresh, SAMPLE).unwrap());
    replacement.recv(&mut [0; 256]).unwrap();
    empty(&replacement);
    empty(&original);
    assert_eq!(f.history().len(), HEADER.len() + 2 * ENTRY_SIZE);
    let req = f
        .discovery()
        .scan(Instant::now() + LOCAL_SUBMISSION)
        .unwrap()
        .unwrap();
    fs::remove_file(f.ask.join("sck.2")).unwrap();
    let stranger = UnixDatagram::bind(f.ask.join("sck.2")).unwrap();
    stranger.set_nonblocking(true).unwrap();
    assert!(req.live().is_err());
    // Even after unlink/rebind the connected descriptor cannot deliver to the replacement.
    let _ = req.peer.send(b"+fixture");
    empty(&stranger);
}

#[test]
fn expiry_withdrawal_and_loss_of_continuity_invalidate_id() {
    let f = Fixture::new();
    let peer = f.make(1);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    let path = f.ask.join("ask.1");
    let orig = fs::read_to_string(&path).unwrap();
    fs::write(&path, orig.replace("NotAfter=0", "NotAfter=1")).unwrap();
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    fs::write(&path, orig.replace("PID=47", "PID=+47")).unwrap();
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::Unavailable
    );
    fs::write(&path, orig).unwrap();
    let next = f.pending(&mut t);
    assert_ne!(id, next);
    assert!(t.refresh(Err(invalid()), &f.proc).is_err());
    assert_ne!(next, f.pending(&mut t));
    fs::remove_file(path).unwrap();
    assert_eq!(
        f.accept(&mut t, next, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    empty(&peer);
    assert_eq!(f.history(), HEADER);
}

#[test]
fn new_publisher_must_wait_for_old_process_to_finish() {
    let f = Fixture::new();
    let first = f.make(1);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    let _transaction = f.accept(&mut t, id, SAMPLE).unwrap();
    let _ = first.recv(&mut [0; 256]).unwrap();
    fs::remove_file(f.ask.join("ask.1")).unwrap();
    let second = f.make(2);
    let old = f.proc.join("47");
    fs::rename(&old, f.proc.join("48")).unwrap();
    fs::create_dir(&old).unwrap();
    fs::copy(f.proc.join("48/stat"), old.join("stat")).unwrap();
    let file = f.ask.join("ask.2");
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("PID=47", "PID=48"),
    )
    .unwrap();
    assert_eq!(t.refresh(f.scan(), &f.proc).unwrap(), Status::NotAwaiting);
    let retired = f.history();
    assert_eq!(
        f.accept(&mut t, id, SAMPLE).unwrap_err(),
        UnlockResult::NoPending
    );
    assert_eq!(f.history(), retired);
    empty(&first);
    empty(&second);
    fs::remove_dir_all(&old).unwrap();
    assert_eq!(
        t.observation(f.scan(), &f.proc),
        Some(UnlockResult::NewRequest)
    );
}

#[test]
fn unfinished_record_and_socket_ownership_ambiguity_fail_closed() {
    let f = Fixture::new();
    let _peer = f.make(1);
    let path = f.temp.path().join("record");
    fs::write(&path, [1; 7]).unwrap();
    mode(&path, 0o600);
    assert!(Tracker::open(&path, f.owner).is_err());
    let table = f.proc.join("47/net/unix");
    let row = fs::read(&table).unwrap();
    fs::write(&table, row.repeat(2)).unwrap();
    assert!(f.scan().is_err());
    fs::write(&table, b"").unwrap();
    assert!(f.scan().is_err());
}

#[test]
fn real_linux_socket_table_matches_bound_datagram_descriptor() {
    let tmp = tempfile::tempdir().unwrap();
    let path = PathBuf::from(format!("{}//sck.abc", tmp.path().display()));
    let socket = UnixDatagram::bind(&path).unwrap();
    // Isolate the pathname and fd to this temporary socket. A busy host can
    // exceed the production table cap, so use only the kernel row for our fd.
    use std::io::BufRead;
    let suffix = format!(" {}", path.display());
    let row = io::BufReader::new(File::open("/proc/self/net/unix").unwrap())
        .split(b'\n')
        .map(Result::unwrap)
        .find(|line| line.ends_with(suffix.as_bytes()))
        .unwrap();
    fs::create_dir(tmp.path().join("net")).unwrap();
    fs::write(tmp.path().join("net/unix"), row).unwrap();
    let holder = request::socket_fd_link(tmp.path(), path.to_str().unwrap()).unwrap();
    assert_eq!(
        fs::read_link(format!("/proc/self/fd/{}", socket.as_raw_fd())).unwrap(),
        Path::new(&holder)
    );
}

#[test]
fn partial_appends_and_invalid_history_fail_closed() {
    let f = Fixture::new();
    let _first = f.make(1);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    drop(f.accept(&mut t, id, SAMPLE).unwrap());
    drop(t);
    let path = f.temp.path().join("record");
    let committed = fs::read(&path).unwrap();
    for length in 0..HEADER.len() {
        fs::write(&path, &HEADER[..length]).unwrap();
        assert!(Tracker::open(&path, f.owner).is_err());
    }
    for length in 1..ENTRY_SIZE {
        let mut partial = committed.clone();
        partial.extend_from_slice(&committed[HEADER.len()..][..length]);
        fs::write(&path, partial).unwrap();
        assert!(Tracker::open(&path, f.owner).is_err());
    }
    let mut malformed = committed.clone();
    malformed[HEADER.len()] ^= 1;
    fs::write(&path, malformed).unwrap();
    assert!(Tracker::open(&path, f.owner).is_err());
    fs::write(&path, [&committed[..], &committed[HEADER.len()..]].concat()).unwrap();
    assert!(Tracker::open(&path, f.owner).is_err());
    fs::write(&path, committed).unwrap();
    assert_eq!(
        f.tracker().refresh(f.scan(), &f.proc).unwrap(),
        Status::NotAwaiting
    );
}

#[test]
fn earlier_consumed_request_cannot_return_after_another_handoff() {
    let f = Fixture::new();
    let first = f.make(1);
    let mut t = f.tracker();
    let id = f.pending(&mut t);
    let transaction = f.accept(&mut t, id, SAMPLE).unwrap();
    first.recv(&mut [0; 256]).unwrap();
    fs::rename(f.ask.join("ask.1"), f.temp.path().join("hidden")).unwrap();
    let second = f.make(2);
    let next = f.pending(&mut t);
    let retired = f.history();
    for (submission_id, bytes, rejection) in [
        (id, SAMPLE, UnlockResult::Stale),
        (next, &b"bad\0"[..], UnlockResult::UnsupportedPassphrase),
        (next, SAMPLE, UnlockResult::Busy),
    ] {
        assert_eq!(
            f.accept(&mut t, submission_id, bytes).unwrap_err(),
            rejection
        );
        assert_eq!(f.history(), retired);
        empty(&first);
        empty(&second);
    }
    assert_eq!(
        t.observation(f.scan(), &f.proc),
        Some(UnlockResult::NewRequest)
    );
    drop(transaction);
    assert_eq!(f.pending(&mut t), next);
    drop(f.accept(&mut t, next, SAMPLE).unwrap());
    second.recv(&mut [0; 256]).unwrap();
    let retired = f.history();
    fs::remove_file(f.ask.join("ask.2")).unwrap();
    fs::rename(f.temp.path().join("hidden"), f.ask.join("ask.1")).unwrap();
    for _ in 0..2 {
        assert_eq!(t.refresh(f.scan(), &f.proc).unwrap(), Status::NotAwaiting);
        assert_eq!(
            f.accept(&mut t, id, SAMPLE).unwrap_err(),
            UnlockResult::NoPending
        );
        assert_eq!(f.history(), retired);
        empty(&first);
        empty(&second);
        drop(t);
        t = f.tracker();
    }
}

#[tokio::test]
async fn aborting_observation_releases_only_transaction_ownership() {
    let f = Fixture::new();
    let first = f.make(1);
    let mut state = f.tracker();
    let id = f.pending(&mut state);
    let transaction = f.accept(&mut state, id, SAMPLE).unwrap();
    first.recv(&mut [0; 256]).unwrap();
    let retired = f.history();
    let source = Arc::new(Mutex::new(Systemd {
        target: Target::unavailable_fixture(),
        state,
    }));
    let submission = Submission::Observe(source.clone(), transaction);
    // Poll the production observer into its sleep, then abort its worker.
    let mut result = Box::pin(submission.result());
    assert!(
        tokio::time::timeout(Duration::ZERO, &mut result)
            .await
            .is_err()
    );
    let worker = tokio::spawn(result);
    let (second, next) = {
        let mut locked = source.try_lock().unwrap();
        assert_eq!(
            f.accept(&mut locked.state, id, SAMPLE).unwrap_err(),
            UnlockResult::NoPending
        );
        fs::rename(f.ask.join("ask.1"), f.temp.path().join("spent")).unwrap();
        let second = f.make(2);
        let next = f.pending(&mut locked.state);
        assert_eq!(
            f.accept(&mut locked.state, next, SAMPLE).unwrap_err(),
            UnlockResult::Busy
        );
        (second, next)
    };
    worker.abort();
    assert!(worker.await.unwrap_err().is_cancelled());
    assert_eq!(f.history(), retired);
    empty(&first);
    empty(&second);
    let mut locked = source.try_lock().unwrap();
    drop(f.accept(&mut locked.state, next, SAMPLE).unwrap());
    second.recv(&mut [0; 256]).unwrap();
    empty(&second);
    assert_eq!(f.history().len(), retired.len() + ENTRY_SIZE);
}

#[test]
fn full_history_stays_bounded_across_restart() {
    let f = Fixture::new();
    let _peer = f.make(1);
    let path = f.temp.path().join("record");
    let t = f.tracker();
    let mut file = OpenOptions::new().append(true).open(&path).unwrap();
    for n in 0..MAX_ATTEMPTS {
        let entry = Consumed {
            ask: 1000 + n as u64,
            socket: 2000 + n as u64,
            origin: Origin {
                pid: 47,
                start: 1234,
            },
        };
        file.write_all(&entry.bytes()).unwrap();
    }
    drop(t);
    let mut full = f.tracker();
    assert!(full.refresh(f.scan(), &f.proc).is_err());
    assert!(Tracker::open(&path, f.owner).is_err());
    drop(full);
    file.write_all(&[0]).unwrap();
    assert!(Tracker::open(&path, f.owner).is_err());
}
