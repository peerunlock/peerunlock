use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    sync::{Arc, Barrier},
    thread,
};

use peerunlock_core::identity::{initialize, load};
#[cfg(target_os = "linux")]
use rustix::fs::{CWD, Mode, mkfifoat};

#[test]
fn generates_persists_and_keeps_independent_identities_distinct() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("private/nested/identity.key");
    let first = initialize(&path).unwrap().public();
    assert_eq!(load(&path).unwrap().public(), first);
    assert_eq!(load(&path).unwrap().public(), first);
    assert_ne!(
        initialize(&directory.path().join("other.key"))
            .unwrap()
            .public(),
        first
    );
    assert_eq!(fs::metadata(&path).unwrap().len(), 32);
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
        0o700
    );
}

#[test]
fn refuses_to_replace_valid_invalid_or_symlink_entries() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("identity.key");
    let original = initialize(&path).unwrap().public();
    assert_eq!(
        initialize(&path).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(load(&path).unwrap().public(), original);
    fs::write(&path, b"invalid-secret-marker").unwrap();
    assert!(initialize(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"invalid-secret-marker");
    fs::remove_file(&path).unwrap();
    let missing_target = directory.path().join("missing.key");
    symlink(&missing_target, &path).unwrap();
    assert!(initialize(&path).is_err());
    assert!(!missing_target.exists());
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(initialize(&path).is_err());
    assert!(path.is_dir());
}

#[test]
fn fails_closed_for_missing_malformed_and_oversized_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("identity.key");
    assert_eq!(load(&path).unwrap_err().kind(), ErrorKind::NotFound);
    assert!(!path.exists());
    initialize(&path).unwrap();
    for bytes in [Vec::new(), vec![0; 31], vec![0; 33], vec![0; 1024 * 1024]] {
        fs::write(&path, &bytes).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(fs::metadata(&path).unwrap().len(), bytes.len() as u64);
    }
}

#[test]
fn rejects_exposed_files_symlinks_and_directories() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("identity.key");
    let public = initialize(&path).unwrap().public();
    // Use the sticky bit to exercise special-mode rejection: build sandboxes
    // may forbid setting setuid/setgid bits even on disposable files.
    for mode in [0o644, 0o640, 0o604, 0o700, 0o000, 0o200, 0o1600] {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(load(&path).unwrap().public(), public);
    let link = directory.path().join("link.key");
    symlink(&path, &link).unwrap();
    assert!(load(&link).is_err());
    assert!(load(directory.path()).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn rejects_fifo_without_waiting_for_a_writer() {
    let directory = tempfile::tempdir().unwrap();
    let fifo = directory.path().join("fifo.key");
    mkfifoat(CWD, &fifo, Mode::RUSR | Mode::WUSR).unwrap();
    assert!(load(&fifo).is_err());
}

#[test]
fn rejects_writable_or_symlink_creation_directories() {
    let directory = tempfile::tempdir().unwrap();
    let writable = directory.path().join("writable");
    fs::create_dir(&writable).unwrap();
    fs::set_permissions(&writable, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(initialize(&writable.join("identity.key")).is_err());
    let link = directory.path().join("link");
    symlink(directory.path(), &link).unwrap();
    assert!(initialize(&link.join("identity.key")).is_err());
    assert!(!directory.path().join("identity.key").exists());
}

#[test]
fn concurrent_initialization_publishes_exactly_one_identity() {
    let directory = tempfile::tempdir().unwrap();
    let path = Arc::new(directory.path().join("identity.key"));
    let barrier = Arc::new(Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let path = path.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                initialize(&path).map(|key| key.public())
            })
        })
        .collect();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let winners: Vec<_> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(winners.len(), 1);
    assert_eq!(load(&path).unwrap().public(), *winners[0]);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}
