//! Local, administrator-verified server pins. No private identity or network access.
use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

use iroh::EndpointId;
use rustix::{fs::OFlags, process::geteuid};

const HEADER: &str = "name\tendpoint-id\n";
const MAX_NAMES: usize = 1024;
const MAX_BYTES: usize = HEADER.len() + MAX_NAMES * (32 + 1 + 64 + 1);
type Pins = BTreeMap<String, EndpointId>;

pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if !(1..=32).contains(&name.len())
        || !name.as_bytes()[0].is_ascii_lowercase()
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err(
            "use a server name of 1–32 lowercase ASCII letters, digits or hyphens, beginning with a letter, or supply a valid endpoint ID to ping or status",
        );
    }
    // The 32-byte limit excludes both Iroh encodings (52 base32 or 64 hex digits).
    Ok(())
}

pub fn unknown(name: &str) -> String {
    format!(
        "unknown server '{name}'; run 'peerunlock list' or 'peerunlock pair {name} <verified-server-id>'"
    )
}

fn trusted_ancestor(part: Component<'_>, owner: u32, mode: u32, uid: u32) -> bool {
    let shared_writes = mode & 0o022 != 0;
    if owner == 0 || owner == uid {
        // The sticky bit protects trusted children in shared directories such as /tmp.
        return !shared_writes || mode & 0o1000 != 0;
    }
    // Trust the administrator who supplied the process root. In a build
    // namespace its host owner can be unmapped. Never extend this to children.
    part == Component::RootDir && !shared_writes
}

fn directory(path: &Path, create: bool) -> io::Result<Option<(PathBuf, File)>> {
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(io::Error::other(
            "enrollment directory path cannot contain '..'",
        ));
    }
    let absolute = std::path::absolute(path)?;
    let mut current = PathBuf::new();
    let uid = geteuid().as_raw();
    for part in absolute.components() {
        current.push(part);
        let meta = match fs::symlink_metadata(&current) {
            Err(e) if e.kind() == ErrorKind::NotFound && create => {
                match DirBuilder::new().mode(0o700).create(&current) {
                    Ok(()) => File::open(current.parent().expect("new directory has parent"))?
                        .sync_all()?,
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(e),
                }
                fs::symlink_metadata(&current)?
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        if !meta.is_dir() || !trusted_ancestor(part, meta.uid(), meta.mode(), uid) {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                format!(
                    "unsafe enrollment directory component {} (owner {}, mode {:04o}); use trusted directories without symlinks",
                    current.display(),
                    meta.uid(),
                    meta.mode() & 0o7777
                ),
            ));
        }
    }
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::DIRECTORY | OFlags::NOFOLLOW).bits() as i32)
        .open(&current)?;
    let meta = dir.metadata()?;
    if meta.uid() != uid || meta.mode() & 0o7777 != 0o700 {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "enrollment directory must be owned by the current user with mode 0700",
        ));
    }
    Ok(Some((current, dir)))
}

fn read(dir: &Path) -> io::Result<Pins> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(dir.join("servers.tsv"))
    {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Pins::new()),
        result => result?,
    };
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.uid() != geteuid().as_raw()
        || !matches!(meta.mode() & 0o7777, 0o600 | 0o400)
    {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "servers.tsv must be a current-user-owned regular file with mode 0600 or 0400",
        ));
    }

    let mut data = String::new();
    file.take(MAX_BYTES as u64 + 1).read_to_string(&mut data)?;
    let malformed = || {
        io::Error::new(
            ErrorKind::InvalidData,
            "malformed or oversized servers.tsv; inspect the enrollment file",
        )
    };
    if data.len() > MAX_BYTES || !data.ends_with('\n') {
        return Err(malformed());
    }
    let mut pins = Pins::new();
    for line in data
        .strip_prefix(HEADER)
        .ok_or_else(malformed)?
        .split_terminator('\n')
    {
        let (name, id) = line.split_once('\t').ok_or_else(malformed)?;
        validate_name(name).map_err(|_| malformed())?;
        let id = id.parse::<EndpointId>().map_err(|_| malformed())?;
        if pins.len() == MAX_NAMES || pins.insert(name.to_owned(), id).is_some() {
            return Err(malformed());
        }
    }
    Ok(pins)
}

pub fn list(path: &Path) -> io::Result<Pins> {
    match directory(path, false)? {
        Some((dir, _)) => read(&dir),
        None => Ok(Pins::new()),
    }
}

/// Some(id) enrolls, None removes. Lock the stable directory inode, since
/// atomic replacement changes the data file's inode on every update.
pub fn update(path: &Path, name: &str, enroll: Option<EndpointId>) -> io::Result<()> {
    validate_name(name).map_err(io::Error::other)?;
    let (dir, lock) =
        directory(path, enroll.is_some())?.ok_or_else(|| io::Error::other(unknown(name)))?;
    lock.lock()?;
    let mut pins = read(&dir)?;
    if let Some(id) = enroll {
        if let Some(previous) = pins.get(name) {
            return if *previous == id {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "'{name}' is pinned to a different identity; verify the replacement, then explicitly unpair and pair again"
                )))
            };
        }
        if pins.len() == MAX_NAMES {
            return Err(io::Error::other("enrollment limit of 1024 servers reached"));
        }
        pins.insert(name.to_owned(), id);
    } else if pins.remove(name).is_none() {
        return Err(io::Error::other(unknown(name)));
    }

    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    // A restrictive umask must not publish a replacement the user cannot read.
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    temp.write_all(HEADER.as_bytes())?;
    for (alias, id) in pins {
        writeln!(temp, "{alias}\t{id}")?;
    }
    temp.as_file().sync_all()?;
    temp.persist(dir.join("servers.tsv"))?;
    lock.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn unmapped_owner_is_accepted_only_for_a_protected_process_root() {
        let builder = 1000;
        let unmapped = 65534;
        let root = Component::RootDir;
        let build = Component::Normal(OsStr::new("build"));
        assert!(trusted_ancestor(root, unmapped, 0o750, builder));
        assert!(trusted_ancestor(build, builder, 0o700, builder));
        for mode in [0o750, 0o755, 0o1777] {
            assert!(!trusted_ancestor(build, unmapped, mode, builder));
        }
        for mode in [0o770, 0o757, 0o1777] {
            assert!(!trusted_ancestor(root, unmapped, mode, builder));
        }
    }
}
