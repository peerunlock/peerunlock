fn main() -> std::process::ExitCode {
    peerunlock_core::command::run(
        "peerunlockd",
        env!("CARGO_PKG_VERSION"),
        peerunlock_core::command::Role::Daemon,
    )
}
