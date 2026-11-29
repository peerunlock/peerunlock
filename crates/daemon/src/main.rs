mod backend;
mod network;
mod systemd;

use std::{collections::HashSet, net::SocketAddr, path::PathBuf, process::ExitCode};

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
    peerunlock_core::protect_process()?;
    let serve = Command::new("serve")
        .arg(
            Arg::new("luks-uuid")
                .long("luks-uuid")
                .value_name("UUID")
                .requires_all(["mapping", "systemd-cryptsetup"])
                .help("Enable systemd handoff for this LUKS2 UUID"),
        )
        .arg(
            Arg::new("mapping")
                .long("mapping")
                .value_name("NAME")
                .requires("luks-uuid")
                .help("Expected dm-crypt mapping name"),
        )
        .arg(
            Arg::new("systemd-cryptsetup")
                .long("systemd-cryptsetup")
                .value_name("PATH")
                .requires("luks-uuid")
                .value_parser(value_parser!(PathBuf))
                .help("Absolute path to the trusted systemd-cryptsetup executable"),
        )
        .about("Serve authenticated Ping, status and request-bound unlock exchanges")
        .arg(
            Arg::new("direct-bind")
                .long("direct-bind")
                .value_name("IP:PORT")
                .value_parser(value_parser!(SocketAddr))
                .help("Bind this numeric address with public discovery and relays disabled"),
        )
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
    let backend = match options.get_one::<String>("luks-uuid") {
        None => backend::Backend::Unconfigured,
        Some(uuid) => backend::Backend::Systemd(systemd::Systemd::open(
            uuid,
            options
                .get_one::<String>("mapping")
                .expect("required mapping"),
            options
                .get_one::<PathBuf>("systemd-cryptsetup")
                .expect("required executable"),
        )?),
    };
    let allowed = options
        .get_many::<EndpointId>("authorized-peer")
        .expect("required allowlist")
        .copied()
        .collect();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "cannot start network runtime")?
        .block_on(run_server(
            key,
            allowed,
            backend,
            options.get_one::<SocketAddr>("direct-bind").copied(),
        ))
}

async fn run_server(
    key: SecretKey,
    allowed: HashSet<EndpointId>,
    backend: backend::Backend,
    direct: Option<SocketAddr>,
) -> Result<(), String> {
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| "cannot handle SIGINT")?;
    let mut terminate = signal(SignalKind::terminate()).map_err(|_| "cannot handle SIGTERM")?;
    let builder = match direct {
        Some(ip) => Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr(ip)
            .map_err(|_| "invalid direct bind address")?,
        None => Endpoint::builder(presets::N0),
    };
    let ep = bind(builder.alpns(vec![peerunlock_protocol::ALPN.to_vec()]), key).await?;
    println!("Local endpoint bound. Server ID: {}", ep.id());
    let result = network::serve(&ep, allowed, backend, async {
        tokio::select! { _ = interrupt.recv() => (), _ = terminate.recv() => () }
    })
    .await;
    ep.close().await;
    result.map_err(String::from)
}
