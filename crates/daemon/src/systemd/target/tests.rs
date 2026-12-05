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
