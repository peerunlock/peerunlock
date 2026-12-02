//! Trusted local target and the evidence required to report it open.
use super::{bounded, ensure, fd_path, inode, pin};
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io,
    os::unix::fs::{FileExt, FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
};

pub(super) struct Target {
    pub source: PathBuf,
    pub name: String,
    pub executable: File,
    pub id: String,
    uuid: String,
    source_node: File,
}

fn valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}

fn device_number(m: &Metadata) -> io::Result<String> {
    ensure(m.file_type().is_block_device())?;
    Ok(format!(
        "{}:{}",
        rustix::fs::major(m.rdev()),
        rustix::fs::minor(m.rdev())
    ))
}

// Identify the primary LUKS2 binary header. cryptsetup validates and operates
// on the volume itself. No keyslot or encrypted data is read by this backend.
fn check_luks2(device: &File, uuid: &str) -> io::Result<()> {
    let mut prefix = [0; 8];
    device.read_exact_at(&mut prefix, 0)?;
    ensure(&prefix == b"LUKS\xba\xbe\0\x02")?;
    let mut disk_uuid = [0; 37];
    device.read_exact_at(&mut disk_uuid, 168)?;
    ensure(&disk_uuid[..36] == uuid.as_bytes() && disk_uuid[36] == 0)
}

impl Target {
    pub fn open(uuid: &str, name: &str, exe: &Path) -> Result<Self, &'static str> {
        if !valid_uuid(uuid)
            || name.is_empty()
            || name.len() > 64
            || !name.as_bytes()[0].is_ascii_alphanumeric()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("expected a lowercase canonical LUKS UUID and a simple mapping name");
        }
        if !exe.is_absolute() {
            return Err("expected an absolute systemd-cryptsetup executable path");
        }
        let resolved = fs::canonicalize(exe).map_err(|_| "cannot resolve configured executable")?;
        let executable = pin(&resolved).map_err(|_| "cannot open configured executable")?;
        let m = executable
            .metadata()
            .map_err(|_| "cannot verify configured executable")?;
        if !m.is_file() || m.uid() != 0 || m.mode() & 0o022 != 0 || m.mode() & 0o111 == 0 {
            return Err("unsafe configured executable");
        }
        let source = Path::new("/dev/disk/by-uuid").join(uuid);
        // Resolve the trusted udev link once and retain the block node inode.
        let source_node =
            pin(&fs::canonicalize(&source).map_err(|_| "configured LUKS device missing")?)
                .map_err(|_| "cannot pin configured device")?;
        device_number(&source_node.metadata().map_err(|_| "cannot verify device")?)
            .map_err(|_| "expected configured UUID to identify a block device")?;
        let header =
            File::open(fd_path(&source_node)).map_err(|_| "cannot read configured LUKS header")?;
        check_luks2(&header, uuid).map_err(|_| "expected matching primary LUKS2 header")?;
        Ok(Self {
            id: format!("cryptsetup:{}", source.display()),
            source,
            name: name.into(),
            uuid: uuid.into(),
            executable,
            source_node,
        })
    }

    pub fn mapped(&self) -> io::Result<bool> {
        let device = self.source_node.metadata()?;
        ensure(inode(&device) == inode(&fs::metadata(&self.source)?))?;
        let mapping = Path::new("/dev/mapper").join(&self.name);
        // These are trusted udev/sysfs symlinks. Keep both resolved inodes
        // alive while reading attributes so teardown cannot recycle them.
        let follow = |p: &Path| -> io::Result<File> {
            use rustix::fs::{Mode, OFlags, open};
            Ok(open(p, OFlags::PATH | OFlags::CLOEXEC, Mode::empty())?.into())
        };
        let node = match follow(&mapping) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let metadata = node.metadata()?;
        let sys = follow(&Path::new("/sys/dev/block").join(device_number(&metadata)?))?;
        verify_dm(
            &fd_path(&sys),
            &self.name,
            &self.uuid,
            &device_number(&device)?,
        )?;
        ensure(inode(&fs::metadata(&mapping)?) == inode(&metadata))?;
        Ok(true)
    }
}

pub(super) fn check_command(data: &[u8], name: &str, source: &[u8]) -> io::Result<()> {
    let data = data.strip_suffix(&[0]).ok_or_else(super::invalid)?;
    let args: Vec<_> = data.split(|b| *b == 0).take(7).collect();
    let [_, b"attach", mapping, device, key, options] = &args[..] else {
        return Err(super::invalid());
    };
    ensure(
        *mapping == name.as_bytes() && *device == source && matches!(*key, b"" | b"-" | b"none"),
    )?;
    // A closed subset avoids escaped separators, duplicate cache options,
    // detached headers, verification prompts and other acquisition modes.
    let mut seen = BTreeSet::new();
    let options = std::str::from_utf8(options).map_err(|_| super::invalid())?;
    if options.is_empty() {
        return Ok(()); // The generator emits an empty fourth argument for default options.
    }
    for option in options.split(',') {
        let (key, value) = match option.split_once('=') {
            Some((key, v)) => (key, Some(v)),
            None => (option, None),
        };
        ensure(seen.insert(key))?;
        let supported = match (key, value) {
            (
                "luks" | "noauto" | "discard" | "no-read-workqueue" | "no-write-workqueue"
                | "x-initrd.attach",
                None,
            ) => true,
            ("password-cache", Some(v)) => {
                v == "read-only"
                    || [
                        "yes", "true", "on", "1", "y", "t", "no", "false", "off", "0", "n", "f",
                    ]
                    .iter()
                    .any(|b| v.eq_ignore_ascii_case(b))
            }
            ("timeout", Some(v)) => small_decimal(v.strip_suffix('s').unwrap_or(v), 9),
            ("tries", Some(v)) => small_decimal(v, 3),
            _ => false,
        };
        ensure(supported)?;
    }
    Ok(())
}

fn small_decimal(value: &str, max_digits: usize) -> bool {
    !value.is_empty() && value.len() <= max_digits && value.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn verify_dm(sys: &Path, name: &str, uuid: &str, source: &str) -> io::Result<()> {
    let attr = |p: &Path| bounded(File::open(p)?, 256);
    ensure(attr(&sys.join("dm/name"))?.trim_end() == name)?;
    ensure(
        attr(&sys.join("dm/uuid"))?.trim_end()
            == format!("CRYPT-LUKS2-{}-{name}", uuid.replace('-', "")),
    )?;
    ensure(attr(&sys.join("dm/suspended"))?.trim_end() == "0")?;
    ensure(
        attr(&sys.join("size"))?
            .trim_end()
            .parse::<u64>()
            .is_ok_and(|n| n > 0),
    )?;
    let mut slaves = fs::read_dir(sys.join("slaves"))?;
    let slave = slaves.next().ok_or_else(super::invalid)??;
    ensure(slaves.next().is_none() && attr(&slave.path().join("dev"))?.trim_end() == source)
}

#[cfg(test)]
impl Target {
    // The missing source path makes a real observation inconclusive without accessing a device.
    pub(super) fn unavailable_fixture() -> Self {
        Self {
            source: PathBuf::new(),
            name: String::new(),
            executable: tempfile::tempfile().unwrap(),
            id: String::new(),
            uuid: String::new(),
            source_node: tempfile::tempfile().unwrap(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_distinguishes_held_and_poisoned_backend_lock() {
        use crate::{
            backend::Submission,
            systemd::{Systemd, Tracker},
        };
        use peerunlock_protocol::UnlockResult;
        use std::sync::{Arc, Mutex};
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join("record");
        let state = Tracker::open(&record, rustix::process::geteuid().as_raw()).unwrap();
        // Neither lock error should reach target validation or start a handoff.
        let backend = Arc::new(Mutex::new(Systemd {
            target: Target::unavailable_fixture(),
            state,
        }));
        let history = fs::read(&record).unwrap();
        let held = backend.lock().unwrap();
        assert!(matches!(
            Systemd::accept(&backend, [0; 16], b"fixture"),
            Submission::Immediate(UnlockResult::Busy)
        ));
        drop(held);
        assert!(
            std::panic::catch_unwind(|| {
                let _held = backend.lock().unwrap();
                panic!("fixture lock poisoning");
            })
            .is_err()
        );
        assert!(matches!(
            Systemd::accept(&backend, [0; 16], b"fixture"),
            Submission::Immediate(UnlockResult::Unavailable)
        ));
        assert_eq!(fs::read(record).unwrap(), history);
    }

    #[test]
    fn rejects_wrong_volume_or_unsupported_header() {
        let uuid = "01234567-89ab-cdef-0123-456789abcdef";
        let file = tempfile::tempfile().unwrap();
        file.write_all_at(b"LUKS\xba\xbe\0\x02", 0).unwrap();
        file.write_all_at(uuid.as_bytes(), 168).unwrap();
        file.write_all_at(&[0], 204).unwrap();
        assert!(check_luks2(&file, uuid).is_ok());
        assert!(check_luks2(&file, "11234567-89ab-cdef-0123-456789abcdef").is_err());
        file.write_all_at(&[1], 7).unwrap();
        assert!(check_luks2(&file, uuid).is_err());
        file.set_len(0).unwrap();
        assert!(check_luks2(&file, uuid).is_err());
    }

    #[test]
    fn mapping_requires_luks_uuid_single_source_and_active_table() {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path();
        fs::create_dir_all(sys.join("slaves/vdb")).unwrap();
        fs::create_dir(sys.join("dm")).unwrap();
        for (file, value) in [
            ("dm/name", "vault"),
            ("dm/uuid", "CRYPT-LUKS2-1234-vault"),
            ("slaves/vdb/dev", "8:16"),
            ("dm/suspended", "0"),
            ("size", "128"),
        ] {
            fs::write(sys.join(file), value).unwrap();
        }
        assert!(verify_dm(sys, "vault", "12-34", "8:16").is_ok());
        for (n, u, d) in [
            ("other", "12-34", "8:16"),
            ("vault", "12-35", "8:16"),
            ("vault", "12-34", "8:17"),
        ] {
            assert!(verify_dm(sys, n, u, d).is_err());
        }
        fs::create_dir(sys.join("slaves/vdc")).unwrap();
        assert!(verify_dm(sys, "vault", "12-34", "8:16").is_err());
        fs::remove_dir(sys.join("slaves/vdc")).unwrap();
        fs::write(sys.join("dm/suspended"), "1").unwrap();
        assert!(verify_dm(sys, "vault", "12-34", "8:16").is_err());
    }
}
