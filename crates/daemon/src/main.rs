mod network;

use std::{collections::HashSet, path::PathBuf, process::ExitCode};

use clap::{Arg, ArgAction, Command, value_parser};
use iroh::{Endpoint, endpoint::presets};
use iroh::{EndpointId, SecretKey};
use peerunlock_core::{identity, network::bind};
use tokio::signal::unix::{SignalKind, signal};

const NAME: &str = env!("CARGO_PKG_NAME");

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn execute() -> Result<(), String> {
    let serve = Command::new("serve")
        .about("Serve Ping requests from authorized clients")
        .arg(
            Arg::new("authorized-peer")
                .long("authorized-peer")
                .value_name("CLIENT-ID")
                .required(true)
                .action(ArgAction::Append)
                .value_parser(value_parser!(EndpointId)),
        );
    // Define the option at each level so conflicting paths across a subcommand
    // are rejected. Clap global options would silently prefer the later value.
    let file = Arg::new("identity-file")
        .long("identity-file")
        .value_name("PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Identity file (default /var/lib/peerunlockd/identity.key)");
    let args = Command::new(NAME)
        .version(env!("CARGO_PKG_VERSION"))
        .propagate_version(true)
        .subcommand_required(true)
        .arg(file.clone())
        .subcommand(
            Command::new("init")
                .about("Create an identity and print its public ID")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("id")
                .about("Print the existing public ID")
                .arg(file.clone()),
        )
        .subcommand(serve.arg(file))
        .get_matches();
    let (command, options) = args.subcommand().expect("required subcommand");
    let path = match (
        args.get_one::<PathBuf>("identity-file"),
        options.get_one::<PathBuf>("identity-file"),
    ) {
        (Some(_), Some(_)) => return Err("supply --identity-file only once".into()),
        (Some(path), None) | (None, Some(path)) => path.clone(),
        (None, None) => PathBuf::from("/var/lib/peerunlockd/identity.key"),
    };
    let key = match command {
        "init" => identity::initialize(&path),
        _ => identity::load(&path),
    }.map_err(|error| format!(
        "identity at {}: {error}. Check the selected path, format and permissions. For a new identity, explicitly run {NAME} --identity-file PATH init",
        path.display()
    ))?;
    if command == "init" {
        eprintln!("Identity created at {}", path.display());
    }
    if matches!(command, "id" | "init") {
        println!("{}", key.public());
        return Ok(());
    }
    let allowed = options
        .get_many::<EndpointId>("authorized-peer")
        .expect("required allowlist")
        .copied()
        .collect();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "cannot start network runtime")?
        .block_on(run_server(key, allowed))
}

async fn run_server(key: SecretKey, allowed: HashSet<EndpointId>) -> Result<(), String> {
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| "cannot handle SIGINT")?;
    let mut terminate = signal(SignalKind::terminate()).map_err(|_| "cannot handle SIGTERM")?;
    let ep = bind(
        Endpoint::builder(presets::N0).alpns(vec![peerunlock_protocol::ALPN.to_vec()]),
        key,
    )
    .await?;
    println!("Ready to accept connections. Server ID: {}", ep.id());
    let result = network::serve(&ep, allowed, async {
        tokio::select! { _ = interrupt.recv() => (), _ = terminate.recv() => () }
    })
    .await;
    ep.close().await;
    result.map_err(String::from)
}
