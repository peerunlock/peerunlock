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
