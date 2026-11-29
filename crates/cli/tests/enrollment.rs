//! Each command opens the store in a new process, as a real CLI user would.
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output},
    sync::Barrier,
    thread,
};

use iroh::SecretKey;

fn cli(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_peerunlock"))
        .current_dir(home)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .args(args)
        .output()
        .unwrap()
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn error(output: Output) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

fn id() -> String {
    SecretKey::generate().public().to_string()
}

#[test]
fn offline_enrollment_lifecycle_and_identity_independence() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let run = |args: &[&str]| cli(&home, args);
    let (one, two) = (id(), id());
    assert_eq!(ok(run(&["list"])), "");
    assert!(!home.join("config").exists());
    ok(run(&["pair", "zeta", &one]));
    ok(run(&[
        "--identity-file",
        "missing.key",
        "pair",
        "alpha",
        &two,
    ]));
    ok(run(&["pair", "alpha", &two]));
    assert!(error(run(&["pair", "alpha", &one])).contains("explicitly unpair"));
    assert_eq!(ok(run(&["list"])), format!("alpha\t{two}\nzeta\t{one}\n"));
    assert_eq!(ok(run(&["list", "--enrollment-dir", "independent"])), "");
    assert!(!home.join("missing.key").exists());
    assert!(!home.join("config/peerunlock/identity.key").exists());
    ok(run(&["unpair", "alpha"]));
    assert_eq!(ok(run(&["list"])), format!("zeta\t{one}\n"));
    assert!(error(run(&["ping", "alpha"])).contains("peerunlock pair alpha"));
    assert!(error(run(&["unpair", "alpha"])).contains("unknown server"));
    ok(run(&["pair", "alpha", &one]));
    assert_eq!(ok(run(&["list"])), format!("alpha\t{one}\nzeta\t{one}\n"));
}

#[test]
fn alias_and_identity_syntax_are_disjoint() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let id = id();
    // Iroh accepts base32 as well as lowercase hex. This is a disposable public key.
    let base32 = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    assert!(base32.parse::<iroh::EndpointId>().is_ok());
    for name in [
        "",
        ".",
        "..",
        "../outside",
        "a/b",
        "/tmp",
        "2host",
        "-host",
        "Host",
        "space name",
        "tab\tname",
        "é",
        &"x".repeat(33),
        &id,
        &base32.to_lowercase(),
    ] {
        error(cli(&home, &["pair", "--", name, &id]));
    }
    error(cli(&home, &["pair", "host", "not-an-id"]));
    assert!(!home.join("config").exists());
    ok(cli(&home, &["pair", &"x".repeat(32), base32]));
}

#[test]
fn corrupt_records_fail_the_entire_operation_and_are_preserved() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let run = |args: &[&str]| cli(&home, args);
    let id = id();
    ok(run(&["pair", "host", &id]));
    let file = home.join("config/peerunlock/enrollment/servers.tsv");
    let valid = fs::read_to_string(&file).unwrap();
    for bytes in [
        vec![],
        vec![0xff],
        valid.trim_end().as_bytes().to_vec(),
        format!("{valid}host\t{id}\n").into_bytes(),
        format!("{valid}bad/id\t{id}\n").into_bytes(),
        format!("{valid}bad\tinvalid\n").into_bytes(),
        vec![b'x'; 128 * 1024],
    ] {
        fs::write(&file, &bytes).unwrap();
        for args in [
            &["list"][..],
            &["unpair", "host"],
            &["pair", "another", &id],
            &["ping", "host"],
            &["status", "host"],
            &["status"],
        ] {
            assert!(error(run(args)).contains("enrollment at"));
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
    }
}

#[test]
fn rejects_unsafe_directories_files_symlinks_and_fifos() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let run = |args: &[&str]| cli(&home, args);
    let id = id();
    ok(run(&["pair", "host", &id]));
    let store = home.join("config/peerunlock/enrollment");
    let file = store.join("servers.tsv");
    let perms = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!(perms(&store), 0o700);
    assert_eq!(perms(&file), 0o600);
    for mode in [0o644, 0o000, 0o666] {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        error(run(&["list"]));
        error(run(&["unpair", "host"]));
        assert_eq!(perms(&file), mode);
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(ok(run(&["list"])), format!("host\t{id}\n"));
    fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
    error(run(&["list"]));
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let original = home.join("original");
    fs::rename(&file, &original).unwrap();
    for target in [&original, &home.join("missing")] {
        symlink(target, &file).unwrap();
        error(run(&["list"]));
        error(run(&["pair", "other", &id]));
        assert!(file.is_symlink());
        fs::remove_file(&file).unwrap();
    }
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{CWD, Mode, mkfifoat};
        mkfifoat(CWD, &file, Mode::RUSR | Mode::WUSR).unwrap();
        error(run(&["list"]));
    }
    symlink(&store, home.join("link")).unwrap();
    for dir in ["link", "link/nested", "../escape"] {
        error(run(&["--enrollment-dir", dir, "list"]));
        error(run(&["--enrollment-dir", dir, "pair", "other", &id]));
    }
    assert!(!store.join("nested").exists());
    fs::set_permissions(home.join("config"), fs::Permissions::from_mode(0o777)).unwrap();
    error(run(&["list"]));
}

#[test]
fn concurrent_processes_preserve_distinct_names_and_one_wins_a_conflict() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let peers: Vec<_> = (0..8).map(|n| (format!("host-{n}"), id())).collect();
    let barrier = Barrier::new(peers.len());
    let winners = thread::scope(|scope| {
        let mut workers = Vec::new();
        for (name, id) in &peers {
            let (barrier, home) = (&barrier, &home);
            workers.push(scope.spawn(move || {
                barrier.wait();
                ok(cli(home, &["pair", name, id]));
                cli(home, &["pair", "shared", id]).status.success()
            }));
        }
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(winners.iter().filter(|&&won| won).count(), 1);
    let winner = winners.iter().position(|&won| won).unwrap();
    let mut expected = String::new();
    for (name, id) in &peers {
        expected.push_str(&format!("{name}\t{id}\n"));
    }
    expected.push_str(&format!("shared\t{}\n", peers[winner].1));
    assert_eq!(ok(cli(&home, &["list"])), expected);
}
