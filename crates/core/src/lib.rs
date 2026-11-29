//! Shared identity management and networking.

pub mod identity;
pub mod network;

pub use peerunlock_protocol::ALPN;

/// Call before loading an identity or starting threads. A piped Linux core
/// handler can bypass RLIMIT_CORE, so Linux also disables process dumpability.
pub fn protect_process() -> Result<(), &'static str> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    setrlimit(
        Resource::Core,
        Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    )
    .map_err(|_| "cannot set core dump size limit to zero")?;
    #[cfg(target_os = "linux")]
    rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
        .map_err(|_| "cannot disable Linux process dumpability")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn core_protection_in_child() {
        // Changing the hard limit is irreversible for an ordinary process.
        if std::env::var_os("PEERUNLOCK_HARDENING_TEST_CHILD").is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::core_protection_in_child"])
                .env("PEERUNLOCK_HARDENING_TEST_CHILD", "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        super::protect_process().unwrap();
        use rustix::process::{Resource, getrlimit};
        assert_eq!(getrlimit(Resource::Core).maximum, Some(0));
        #[cfg(target_os = "linux")]
        assert_eq!(
            rustix::process::dumpable_behavior().unwrap(),
            rustix::process::DumpableBehavior::NotDumpable
        );
    }
}
