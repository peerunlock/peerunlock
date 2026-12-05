use peerunlock_core::identity;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

fn invoke(binary: &str, home: &Path, args: &[&str]) -> Output {
    Command::new(binary)
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .current_dir(home)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn daemon_command_contract() {
    let binary = env!("CARGO_BIN_EXE_peerunlockd");
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let args = ["--identity-file", "test.key"];
    let missing = invoke(binary, home, &[args[0], args[1], "id"]);
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    assert!(!home.join("test.key").exists());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("init"));

    let init = invoke(binary, home, &["init", args[0], args[1]]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let expected = identity::load(&home.join("test.key"))
        .unwrap()
        .public()
        .to_string();
    let id = invoke(binary, home, &[args[0], args[1], "id"]);
    assert!(id.status.success());
    assert_eq!(id.stdout, format!("{expected}\n").as_bytes());
    assert_eq!(init.stdout, id.stdout);
    assert_eq!(init.stderr, b"Identity created at test.key\n");
    assert!(id.stderr.is_empty());
    assert_eq!(
        invoke(binary, home, &["id", args[0], args[1]]).stdout,
        id.stdout
    );
    let before = fs::read(home.join("test.key")).unwrap();
    let repeated = invoke(binary, home, &[args[0], args[1], "init"]);
    assert!(!repeated.status.success());
    assert!(repeated.stdout.is_empty());
    assert_eq!(fs::read(home.join("test.key")).unwrap(), before);

    assert!(
        invoke(binary, home, &["init", "--identity-file", "other.key"])
            .status
            .success()
    );
    let other = invoke(binary, home, &["id", "--identity-file", "other.key"]);
    assert_ne!(id.stdout, other.stdout);
    fs::write(home.join("test.key"), b"malformed-secret-marker").unwrap();
    for path in ["missing.key", "test.key"] {
        let invalid = invoke(
            binary,
            home,
            &[
                "--identity-file",
                path,
                "serve",
                "--authorized-peer",
                expected.as_str(),
            ],
        );
        assert!(!invalid.status.success());
        assert!(invalid.stdout.is_empty());
        assert!(String::from_utf8_lossy(&invalid.stderr).contains(path));
        assert!(!String::from_utf8_lossy(&invalid.stderr).contains("malformed-secret-marker"));
    }
    assert!(!home.join("missing.key").exists());
    let invalid = invoke(binary, home, &["id", args[0], args[1]]);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&invalid.stderr).contains("malformed-secret-marker"));
    assert_eq!(
        fs::read(home.join("test.key")).unwrap(),
        b"malformed-secret-marker"
    );
    fs::set_permissions(home.join("other.key"), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        !invoke(binary, home, &["id", "--identity-file", "other.key"])
            .status
            .success()
    );
    for flag in ["--help", "-h"] {
        assert!(invoke(binary, home, &[flag]).status.success());
    }
    for flag in ["--version", "-V"] {
        let output = invoke(binary, home, &[flag]);
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            format!("peerunlockd {}\n", peerunlock_core::BUILD_VERSION).as_bytes()
        );
    }
    for args in [
        vec![],
        vec!["serve"],
        vec![
            "serve",
            "--authorized-peer",
            &expected,
            "--luks-uuid",
            "00000000-0000-0000-0000-000000000000",
        ],
        vec![
            "serve",
            "--authorized-peer",
            &expected,
            "--mapping",
            "vault",
        ],
        vec![
            "serve",
            "--authorized-peer",
            &expected,
            "--systemd-cryptsetup",
            "/bin/systemd-cryptsetup",
        ],
        vec!["init", "extra"],
        vec![
            "--identity-file",
            "test.key",
            "id",
            "--identity-file",
            "other.key",
        ],
        vec!["id", "--identity-file"],
        vec!["id", "id"],
        vec!["init", "--identity-file", "--help"],
        vec!["init", "--identity-file", ""],
        vec![
            "init",
            "--identity-file",
            "a.key",
            "--identity-file",
            "b.key",
        ],
    ] {
        let invalid = invoke(binary, home, &args);
        assert!(!invalid.status.success());
        assert!(invalid.stdout.is_empty());
    }
}

#[test]
fn daemon_default_is_a_dedicated_system_path() {
    // Do not initialize the actual system path, even when tests run as root.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_peerunlockd"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("/var/lib/peerunlockd/identity.key"));
}
