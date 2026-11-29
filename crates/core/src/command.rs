//! Small shared command interface for the two identity-only binaries.

use std::{env, path::PathBuf, process::ExitCode};

use crate::identity;

#[derive(Clone, Copy)]
pub enum Role {
    Client,
    Daemon,
}

fn default_path(role: Role) -> Result<PathBuf, String> {
    if matches!(role, Role::Daemon) {
        return Ok(PathBuf::from("/var/lib/peerunlockd/identity.key"));
    }
    let base = if let Some(config) = env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(config)
    } else {
        PathBuf::from(
            env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .ok_or("HOME is unset; supply --identity-file PATH")?,
        )
        .join(".config")
    };
    if !base.is_absolute() {
        return Err(
            "HOME/XDG_CONFIG_HOME must specify an absolute path; supply --identity-file PATH"
                .into(),
        );
    }
    Ok(base.join("peerunlock/identity.key"))
}

pub fn run(name: &str, version: &str, role: Role) -> ExitCode {
    match execute(name, version, role) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{name}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn execute(name: &str, version: &str, role: Role) -> Result<(), String> {
    let mut command = None;
    let mut path = None;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!(
                    "{name} {version}\n\nUsage: {name} [--identity-file PATH] <init|id>\n\nCommands:\n  init  Create an identity and print its public ID; never overwrite\n  id    Print only the public Iroh endpoint ID\n\nOptions:\n  --identity-file PATH  Use this identity file (also accepted after the command)\n  -h, --help            Show help\n  -V, --version         Show version\n\nDefault identity: {}",
                    match role {
                        Role::Client =>
                            "$XDG_CONFIG_HOME/peerunlock/identity.key (or $HOME/.config/peerunlock/identity.key)",
                        Role::Daemon => "/var/lib/peerunlockd/identity.key",
                    }
                );
                return Ok(());
            }
            Some("--version" | "-V") => {
                println!("{name} {version}");
                return Ok(());
            }
            Some("--identity-file") if path.is_none() => {
                let value = args.next().ok_or("--identity-file requires a path")?;
                if value.is_empty() || value.to_str().is_some_and(|s| s.starts_with('-')) {
                    return Err("--identity-file requires a path".into());
                }
                path = Some(PathBuf::from(value));
            }
            Some("init" | "id") if command.is_none() => command = arg.to_str().map(str::to_owned),
            _ => return Err("unexpected argument; run --help for usage".into()),
        }
    }
    let command = command.ok_or("a command is required; run --help for usage")?;
    let path = match path {
        Some(path) => path,
        None => default_path(role)?,
    };
    let key = match command.as_str() {
        "init" => identity::initialize(&path),
        _ => identity::load(&path),
    }.map_err(|error| format!("cannot {command} identity at {}: {error}. Check the selected path, format and permissions. For a new identity, explicitly run {name} --identity-file PATH init; existing identities are never replaced", path.display()))?;
    if command == "init" {
        eprintln!("Identity created at {}", path.display());
    }
    println!("{}", key.public());
    Ok(())
}
