//! Shared identity management and networking.

/// Executable build identity. The Cargo package version remains the workspace version.
pub const BUILD_VERSION: &str = env!("PEERUNLOCK_DISPLAY_VERSION");

pub mod identity;
pub mod network;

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
mod tests;
