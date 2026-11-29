//! Read the subset of the v262.2 publisher format used for a LUKS2 passphrase.
use super::target::check_command;
use super::{bounded, ensure, fd_path, inode, invalid, pin};
use rustix::time::{ClockId, clock_gettime};
use std::{
    fs::{self, File},
    io,
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixDatagram,
    },
    path::Path,
    time::Instant,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Origin {
    pub pid: u32,
    pub start: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Identity {
    pub origin: Origin,
    pub ask: u64,
    pub socket: u64,
    file_inode: (u64, u64),
    socket_inode: (u64, u64),
    changed: (i64, i64),
    until: u64,
}

pub(super) struct Request {
    pub identity: Identity,
    pub peer: UnixDatagram,
    file: File,
    socket: File,
}

impl Request {
    pub fn live(&self) -> io::Result<()> {
        let m = self.file.metadata()?;
        ensure(
            m.nlink() == 1
                && (m.ctime(), m.ctime_nsec()) == self.identity.changed
                && self.socket.metadata()?.nlink() == 1
                && unexpired(self.identity.until),
        )
    }
}

fn unexpired(until: u64) -> bool {
    let now = clock_gettime(ClockId::Monotonic);
    until == 0 || until > now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1000
}

struct Fields<'a> {
    pid: u32,
    socket: &'a str,
    until: u64,
}

fn decimal(s: &str) -> io::Result<u64> {
    ensure(!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))?;
    s.parse().map_err(|_| invalid())
}

fn parse<'a>(s: &'a str, expected: &str) -> io::Result<Option<Fields<'a>>> {
    let mut fields = [None; 5];
    let mut ask = false;
    let mut seen = false;
    for (i, line) in s.lines().enumerate() {
        ensure(i < 64 && line.len() <= 2048 && !line.bytes().any(|b| b.is_ascii_control()))?;
        if line.starts_with('[') {
            ensure(line.ends_with(']'))?;
            ask = line == "[Ask]";
            if ask {
                ensure(!seen)?;
                seen = true;
            }
        } else if ask && !line.is_empty() && !line.starts_with(['#', ';']) {
            let (k, v) = line.split_once('=').ok_or_else(invalid)?;
            ensure(!k.is_empty() && k.trim() == k)?;
            if let Some(i) = ["Id", "PID", "Socket", "NotAfter", "AcceptCached"]
                .iter()
                .position(|key| *key == k)
            {
                ensure(fields[i].replace(v).is_none())?;
            }
        }
    }
    if fields[0] != Some(expected) {
        return Ok(None);
    }
    let [_, Some(pid), Some(socket), Some(until), Some("0" | "1")] = fields else {
        return Err(invalid());
    };
    let pid = u32::try_from(decimal(pid)?).map_err(|_| invalid())?;
    ensure(pid > 1 && pid <= i32::MAX as u32)?;
    Ok(Some(Fields {
        pid,
        socket,
        until: decimal(until)?,
    }))
}

pub(super) fn start_time(proc: &Path) -> io::Result<u64> {
    let stat = bounded(File::open(proc.join("stat"))?, 4096)?;
    // comm may contain spaces and ')' characters. Field 3 starts after its last ') '.
    decimal(
        stat.rsplit_once(") ")
            .and_then(|(_, s)| s.split_ascii_whitespace().nth(19))
            .ok_or_else(invalid)?,
    )
}

pub(super) struct Discovery<'a> {
    pub dir: &'a Path,
    pub proc_root: &'a Path,
    pub owner: u32,
    pub id: &'a str,
    pub name: &'a str,
    pub source: &'a Path,
    pub executable: &'a File,
}

impl Discovery<'_> {
    pub fn scan(&self, deadline: Instant) -> io::Result<Option<Request>> {
        let dir = match pin(self.dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        let m = dir.metadata()?;
        ensure(m.is_dir() && m.uid() == self.owner && m.mode() & 0o022 == 0)?;
        let mut current = None;
        for (i, entry) in fs::read_dir(fd_path(&dir))?.enumerate() {
            ensure(i < 256 && Instant::now() < deadline)?;
            let entry = entry?;
            let filename = entry.file_name();
            if !filename.as_encoded_bytes().starts_with(b"ask.") {
                continue;
            }
            let path = entry.path();
            let pinned = pin(&path)?;
            let m = pinned.metadata()?;
            ensure(
                m.is_file() && m.nlink() == 1 && m.uid() == self.owner && m.mode() & 0o7022 == 0,
            )?;
            let data = bounded(File::open(fd_path(&pinned))?, 8192)?;
            let Some(fields) = parse(&data, self.id)? else {
                continue;
            };
            if !unexpired(fields.until) {
                continue;
            }
            let ask = decimal(
                filename
                    .to_str()
                    .and_then(|s| s.strip_prefix("ask."))
                    .ok_or_else(invalid)?,
            )?;
            let sock = Path::new(fields.socket);
            let suffix = sock
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("sck."))
                .ok_or_else(invalid)?;
            ensure(suffix.len() <= 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let socket = u64::from_str_radix(suffix, 16).map_err(|_| invalid())?;
            let basename = format!("sck.{socket:x}");
            // v262.2 appends "/sck.<hex>" to an ask directory ending in '/'.
            // Accept the two literal spellings only. Preserve the published
            // spelling for the kernel socket address lookup below.
            ensure(
                fields.socket == format!("{}/{basename}", self.dir.display())
                    || fields.socket == format!("{}//{basename}", self.dir.display()),
            )?;
            let sock_file = pin(&fd_path(&dir).join(basename))?;
            let sm = sock_file.metadata()?;
            ensure(
                sm.file_type().is_socket()
                    && sm.uid() == self.owner
                    && sm.mode() & 0o7777 == 0o600
                    && sm.nlink() == 1,
            )?;
            let origin = self.requester(
                fields.pid,
                inode(&m),
                &self.dir.join(filename),
                fields.socket,
                deadline,
            )?;
            let peer = UnixDatagram::unbound()?;
            peer.set_nonblocking(true)?;
            // Linux follows the procfs magic link to the pinned socket inode.
            // A new socket bound at systemd's old pathname cannot receive this send.
            peer.connect(fd_path(&sock_file))?;
            let request = Request {
                identity: Identity {
                    ask,
                    socket,
                    origin,
                    file_inode: inode(&m),
                    socket_inode: inode(&sm),
                    changed: (m.ctime(), m.ctime_nsec()),
                    until: fields.until,
                },
                file: pinned,
                socket: sock_file,
                peer,
            };
            request.live()?;
            ensure(current.replace(request).is_none())?;
        }
        ensure(Instant::now() < deadline)?;
        Ok(current)
    }

    fn requester(
        &self,
        pid: u32,
        file: (u64, u64),
        path: &Path,
        socket: &str,
        deadline: Instant,
    ) -> io::Result<Origin> {
        // Opening the proc directory pins this PID incarnation for all relative reads.
        let process = pin(&self.proc_root.join(pid.to_string()))?;
        let proc = fd_path(&process);
        ensure(process.metadata()?.uid() == self.owner)?;
        let start = start_time(&proc)?;
        ensure(inode(&fs::metadata(proc.join("exe"))?) == inode(&self.executable.metadata()?))?;
        let cmdline = bounded(File::open(proc.join("cmdline"))?, 4096)?;
        check_command(
            cmdline.as_bytes(),
            self.name,
            self.source.as_os_str().as_encoded_bytes(),
        )?;
        let status = bounded(File::open(proc.join("status"))?, 8192)?;
        let uid = self.owner.to_string();
        ensure(
            status
                .lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .is_some_and(|ids| ids.split_ascii_whitespace().eq([uid.as_str(); 4])),
        )?;
        let socket_link = socket_fd_link(&proc, socket)?;
        let mut held_file = false;
        let mut held_socket = false;
        for (i, entry) in fs::read_dir(proc.join("fd"))?.enumerate() {
            ensure(i < 256 && Instant::now() < deadline)?;
            let fd = entry?.path();
            let link = fs::read_link(&fd)?;
            if link == path {
                held_file |= inode(&fs::metadata(&fd)?) == file;
            } else if link == Path::new(&socket_link) {
                held_socket = true;
            }
        }
        ensure(held_file && held_socket && start_time(&proc)? == start)?;
        Ok(Origin { pid, start })
    }
}

// The socket filesystem inode in /proc/PID/fd differs from the inode in
// the directory. Linux exposes their binding pathname in this namespace's
// Unix socket table. Require exactly one datagram row with that literal path.
pub(super) fn socket_fd_link(proc: &Path, socket: &str) -> io::Result<String> {
    use std::io::Read;
    const LIMIT: u64 = 512 * 1024;
    let mut data = Vec::new();
    File::open(proc.join("net/unix"))?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    ensure(data.len() as u64 <= LIMIT)?;
    let mut result = None;
    for line in data.split(|b| *b == b'\n') {
        let Some(header) = line
            .strip_suffix(socket.as_bytes())
            .and_then(|s| s.strip_suffix(b" "))
        else {
            continue;
        };
        let header = std::str::from_utf8(header).map_err(|_| invalid())?;
        let mut fields = header.split_ascii_whitespace();
        ensure(fields.nth(4) == Some("0002"))?;
        let ino = decimal(fields.nth(1).ok_or_else(invalid)?)?;
        ensure(ino != 0 && fields.next().is_none() && result.replace(ino).is_none())?;
    }
    Ok(format!("socket:[{}]", result.ok_or_else(invalid)?))
}

pub(super) fn process_gone(root: &Path, origin: Origin) -> bool {
    match start_time(&root.join(origin.pid.to_string())) {
        Ok(start) => start != origin.start,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}
