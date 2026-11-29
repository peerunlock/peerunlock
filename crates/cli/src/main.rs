fn main() -> std::process::ExitCode {
    peerunlock_core::command::run(
        "peerunlock",
        env!("CARGO_PKG_VERSION"),
        peerunlock_core::command::Role::Client,
    )
}
