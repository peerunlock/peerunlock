//! Explicit creation and strict loading of file-based Iroh identities.
//!
//! Files contain exactly the 32-byte Ed25519 secret seed used by Iroh.
//! Every 32-byte seed is valid; this format does not detect same-length corruption.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};

use iroh_base::SecretKey;
use rustix::{fs::OFlags, process::geteuid};
use zeroize::Zeroizing;

/// Create a new identity without replacing any existing directory entry.
/// The caller must place the file beneath trusted ancestor directories.
pub fn initialize(path: &Path) -> io::Result<SecretKey> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    let metadata = fs::symlink_metadata(parent)?;
    if !metadata.is_dir() || metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "identity directory must be owned by the current user, must not be a symlink, and must not be writable by group or others",
        ));
    }

    // Tempfile creates a private (0600) file in the destination directory.
    // Publication is atomic and refuses to replace even a dangling symlink.
    let key = SecretKey::generate();
    let seed = Zeroizing::new(key.to_bytes());
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(seed.as_ref())?;
    temporary.as_file().sync_all()?;
    let published = temporary.persist_noclobber(path).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(io::ErrorKind::AlreadyExists,
                "identity path already exists; it was not replaced (use id to inspect it or explicitly choose another path)")
        } else {
            // Do not format PersistError: it owns the temporary secret file.
            io::Error::new(error.error.kind(), "could not publish identity; check the destination directory and inspect the path before retrying")
        }
    })?;
    published.sync_all()?;
    // An error here may leave a complete identity. A retry still cannot replace it.
    File::open(parent)?.sync_all()?;
    Ok(key)
}

/// Load a private, current-user-owned regular file without following a final symlink.
/// Reading is bounded and a FIFO cannot block this operation.
pub fn load(path: &Path) -> io::Result<SecretKey> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != geteuid().as_raw()
        || !matches!(metadata.mode() & 0o7777, 0o400 | 0o600)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "identity must be a regular file owned by the current user with mode 0600 or 0400; check ownership and chmod 600 the file",
        ));
    }
    let mut seed = Zeroizing::new(Vec::with_capacity(33));
    file.take(33).read_to_end(&mut seed)?;
    let bytes: &[u8; 32] = seed.as_slice().try_into().map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData,
            "invalid identity format: expected exactly 32 raw Iroh secret-key bytes; restore the correct identity file")
    })?;
    Ok(SecretKey::from_bytes(bytes))
}
