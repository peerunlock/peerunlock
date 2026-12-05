//! Nix supplies provenance explicitly. Direct Cargo builds inspect only this workspace.
use std::{env, path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir("../..")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn checkout() -> Option<String> {
    // HEAD, staged changes and untracked files can all change independently of
    // the crate's inputs. A missing path asks Cargo to resample the next build.
    println!(
        "cargo::rerun-if-changed={}/git-status-probe",
        env::var("OUT_DIR").unwrap()
    );
    if !Path::new("../../.git").exists() {
        return None;
    }
    let revision = git(&["rev-parse", "--verify", "HEAD"]);
    let status = git(&["status", "--porcelain", "--untracked-files=normal"])?;
    if status.is_empty() {
        revision
    } else {
        Some(format!(
            "{}-dirty",
            revision.as_deref().unwrap_or("unknown")
        ))
    }
}

fn known_revision(revision: &str) -> bool {
    revision.len() == 40
        && revision.bytes().all(|c| c.is_ascii_hexdigit())
        && revision.bytes().any(|c| c != b'0')
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=PEERUNLOCK_BUILD_ID");
    let identity = env::var("PEERUNLOCK_BUILD_ID").ok().or_else(checkout);
    let version = env!("CARGO_PKG_VERSION");
    let id = identity.as_deref().unwrap_or("unknown");
    let display = if id
        .strip_prefix(&format!("v{version}@"))
        .is_some_and(known_revision)
    {
        version.to_owned()
    } else {
        let revision = id.strip_suffix("-dirty").unwrap_or(id);
        let sha = if known_revision(revision) {
            format!("g{}", &revision[..12])
        } else {
            "unknown".to_owned()
        };
        let dirty = if revision == id { "" } else { ".dirty" };
        format!("{version}-dev+{sha}{dirty}")
    };
    println!("cargo::rustc-env=PEERUNLOCK_DISPLAY_VERSION={display}");
}
