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
fn client_command_contract() {
    let binary = env!("CARGO_BIN_EXE_peerunlock");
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
            &["--identity-file", path, "ping", expected.as_str()],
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
            format!("peerunlock {}\n", peerunlock_core::BUILD_VERSION).as_bytes()
        );
    }
    for args in [
        vec![],
        vec!["serve"],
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
fn client_uses_xdg_or_home_without_fallback_on_invalid_configuration() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    let invoke = |xdg: Option<&std::path::Path>, args: &[&str]| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_peerunlock"));
        command
            .env("HOME", home.path())
            .env_remove("XDG_CONFIG_HOME")
            .args(args);
        if let Some(xdg) = xdg {
            command.env("XDG_CONFIG_HOME", xdg);
        }
        command.output().unwrap()
    };
    assert!(invoke(Some(&config), &["init"]).status.success());
    assert!(config.join("peerunlock/identity.key").exists());
    assert!(!home.path().join(".config").exists());
    let id = invoke(Some(&config), &["id"]);
    assert!(id.status.success());
    assert_eq!(id.stdout, invoke(Some(&config), &["id"]).stdout);
    assert!(invoke(None, &["init"]).status.success());
    assert_ne!(id.stdout, invoke(None, &["id"]).stdout);
    assert!(
        !invoke(Some(std::path::Path::new("relative")), &["init"])
            .status
            .success()
    );
}

#[test]
fn client_missing_home_fails_but_explicit_paths_and_help_still_work() {
    let directory = tempfile::tempdir().unwrap();
    let invoke = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_peerunlock"))
            .env_remove("HOME")
            .env_remove("XDG_CONFIG_HOME")
            .current_dir(directory.path())
            .args(args)
            .output()
            .unwrap()
    };
    assert!(!invoke(&["id"]).status.success());
    assert!(!invoke(&["init"]).status.success());
    assert!(invoke(&["--help"]).status.success());
    assert!(invoke(&["--version"]).status.success());
    assert!(
        invoke(&["init", "--identity-file", "explicit.key"])
            .status
            .success()
    );
    assert!(
        invoke(&["id", "--identity-file", "explicit.key"])
            .status
            .success()
    );
}
