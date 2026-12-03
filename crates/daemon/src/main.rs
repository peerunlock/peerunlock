mod backend;
mod listeners;
mod network;
mod systemd;

use std::{collections::HashSet, net::IpAddr, path::PathBuf, process::ExitCode};

use clap::{Arg, ArgAction, Command, value_parser};
use iroh::{EndpointId, SecretKey};
use listeners::Listeners;
use peerunlock_core::identity;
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

fn serve_command() -> Command {
    Command::new("serve")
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
            Arg::new("listen-port")
                .long("listen-port")
                .value_name("PORT")
                .value_parser(value_parser!(u16))
                .default_value("61212")
                .help("UDP listener port (0 allocates a port per socket)"),
        )
        .arg(
            Arg::new("listen-address")
                .long("listen-address")
                .value_name("IP")
                .action(ArgAction::Append)
                .value_parser(value_parser!(IpAddr))
                .default_values(["0.0.0.0", "::"])
                .help("Local UDP address, at most one literal per family"),
        )
        .arg(
            Arg::new("direct-only")
                .long("direct-only")
                .action(ArgAction::SetTrue)
                .help("Accept direct connections only (no public discovery or relays)"),
        )
        .arg(
            Arg::new("authorized-peer")
                .long("authorized-peer")
                .value_name("CLIENT-ID")
                .required(true)
                .action(ArgAction::Append)
                .value_parser(value_parser!(EndpointId)),
        )
}

fn listeners_from_args(options: &clap::ArgMatches) -> Result<Listeners, &'static str> {
    Listeners::new(
        *options.get_one::<u16>("listen-port").expect("default port"),
        options
            .get_many::<IpAddr>("listen-address")
            .expect("default addresses")
            .copied()
            .collect(),
        options.get_flag("direct-only"),
    )
}

fn execute() -> Result<(), String> {
    peerunlock_core::protect_process()?;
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
        .subcommand(serve_command().arg(file))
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
    let listeners = listeners_from_args(options)?;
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
        .block_on(run_server(key, allowed, backend, listeners))
}

async fn run_server(
    key: SecretKey,
    allowed: HashSet<EndpointId>,
    backend: backend::Backend,
    listeners: Listeners,
) -> Result<(), String> {
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| "cannot handle SIGINT")?;
    let mut terminate = signal(SignalKind::terminate()).map_err(|_| "cannot handle SIGTERM")?;
    let ep = listeners.bind(key).await?;
    eprintln!("Bound UDP sockets: {:?}", ep.bound_sockets());
    println!("Local endpoint bound. Server ID: {}", ep.id());
    let result = network::serve(&ep, allowed, backend, async {
        tokio::select! { _ = interrupt.recv() => (), _ = terminate.recv() => () }
    })
    .await;
    ep.close().await;
    result.map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_listener_arguments() {
        let id = SecretKey::generate().public().to_string();
        let parse = |flags: &[&str]| {
            serve_command().try_get_matches_from(
                ["serve", "--authorized-peer", &id]
                    .into_iter()
                    .chain(flags.iter().copied()),
            )
        };
        let defaults = parse(&[]).unwrap();
        assert_eq!(defaults.get_one::<u16>("listen-port"), Some(&61212));
        assert!(!defaults.get_flag("direct-only"));
        assert_eq!(
            defaults
                .get_many::<IpAddr>("listen-address")
                .unwrap()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["0.0.0.0", "::"]
        );
        let single = parse(&[
            "--listen-address",
            "::1",
            "--listen-port",
            "0",
            "--direct-only",
        ])
        .unwrap();
        assert_eq!(
            single.get_many::<IpAddr>("listen-address").unwrap().len(),
            1
        );
        assert_eq!(single.get_one::<u16>("listen-port"), Some(&0));
        assert!(single.get_flag("direct-only"));
        for ip in ["", "host", "[::1]", "192.0.2.1/24", "fe80::1%2"] {
            assert!(parse(&["--listen-address", ip]).is_err(), "{ip}");
        }
        assert!(parse(&["--listen-address"]).is_err());
        assert!(parse(&["--listen-port", "65536"]).is_err());
    }
}
