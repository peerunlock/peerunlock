use super::*;
use std::ffi::OsStr;

#[test]
fn unmapped_owner_is_accepted_only_for_a_protected_process_root() {
    let builder = 1000;
    let unmapped = 65534;
    let root = Component::RootDir;
    let build = Component::Normal(OsStr::new("build"));
    assert!(trusted_ancestor(root, unmapped, 0o750, builder));
    assert!(trusted_ancestor(build, builder, 0o700, builder));
    for mode in [0o750, 0o755, 0o1777] {
        assert!(!trusted_ancestor(build, unmapped, mode, builder));
    }
    for mode in [0o770, 0o757, 0o1777] {
        assert!(!trusted_ancestor(root, unmapped, mode, builder));
    }
}
