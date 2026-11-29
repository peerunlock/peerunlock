mod enrollment;

use std::{env, net::SocketAddr, path::PathBuf, process::ExitCode};

use clap::{Arg, ArgMatches, Command, value_parser};
use iroh::{Endpoint, endpoint::presets};
use iroh::{EndpointAddr, EndpointId, SecretKey};
use peerunlock::network;
use peerunlock_core::{
    identity,
    network::{CONNECT, REQUEST, bind},
};

const NAME: &str = env!("CARGO_PKG_NAME");

fn config_dir(option: &str) -> Result<PathBuf, String> {
    let base = if let Some(config) = env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(config)
    } else {
        PathBuf::from(
            env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("HOME is unset; supply --{option} PATH"))?,
        )
        .join(".config")
    };
    if !base.is_absolute() {
        return Err(format!(
            "HOME/XDG_CONFIG_HOME must specify an absolute path; supply --{option} PATH"
        ));
    }
    Ok(base.join("peerunlock"))
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn selected_path(
    args: &ArgMatches,
    options: &ArgMatches,
    flag: &str,
    default: &str,
) -> Result<PathBuf, String> {
    match (
        args.get_one::<PathBuf>(flag),
        options.get_one::<PathBuf>(flag),
    ) {
        (Some(_), Some(_)) => Err(format!("supply --{flag} only once")),
        (Some(path), None) | (None, Some(path)) => Ok(path.clone()),
        (None, None) => Ok(config_dir(flag)?.join(default)),
    }
}

fn arguments() -> ArgMatches {
    let server_id = Arg::new("server-id")
        .required(true)
        .value_parser(value_parser!(EndpointId));
    let name = Arg::new("name").required(true);
    let commands = [
        Command::new("init").about("Create an identity and print its public ID"),
        Command::new("id").about("Print the existing public ID"),
        Command::new("pair")
            .about("Locally pin a server ID verified out of band")
            .arg(name.clone())
            .arg(server_id),
        Command::new("unpair")
            .about("Remove a local server enrollment")
            .arg(name),
        Command::new("list").about("List locally enrolled names and server IDs"),
        Command::new("ping")
            .about("Ping an enrolled name or an explicitly trusted server ID")
            .arg(Arg::new("name-or-server-id").required(true))
            .arg(
                Arg::new("direct-addr")
                    .long("direct-addr")
                    .value_name("IP:PORT")
                    .value_parser(value_parser!(SocketAddr))
                    .help("Dial this numeric address with public discovery and relays disabled"),
            ),
    ];
    // Define options at each level so conflicting paths across a subcommand are rejected.
    let file = Arg::new("identity-file")
        .long("identity-file")
        .value_name("PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Identity file (default $XDG_CONFIG_HOME/peerunlock/identity.key or $HOME/.config/peerunlock/identity.key)");
    let store = Arg::new("enrollment-dir")
        .long("enrollment-dir").value_name("DIR").value_parser(value_parser!(PathBuf))
        .help("Private directory for server pins (default peerunlock/enrollment in the XDG config directory)");
    Command::new(NAME)
        .version(env!("CARGO_PKG_VERSION"))
        .propagate_version(true)
        .subcommand_required(true)
        .arg(file.clone())
        .arg(store.clone())
        .subcommands(
            commands
                .into_iter()
                .map(|c| c.arg(file.clone()).arg(store.clone())),
        )
        .get_matches()
}

fn execute() -> Result<(), String> {
    let args = arguments();
    let (command, options) = args.subcommand().expect("required subcommand");
    let store_path = || selected_path(&args, options, "enrollment-dir", "enrollment");
    let load_identity = |create: bool| -> Result<SecretKey, String> {
        let path = selected_path(&args, options, "identity-file", "identity.key")?;
        let result = if create {
            identity::initialize(&path)
        } else {
            identity::load(&path)
        };
        let key = result.map_err(|error| format!(
                "identity at {}: {error}. Check the selected path, format and permissions. For a new identity, explicitly run {NAME} --identity-file PATH init",
                path.display()
            ))?;
        if create {
            eprintln!("Identity created at {}", path.display());
        }
        Ok(key)
    };
    let list = || {
        let dir = store_path()?;
        enrollment::list(&dir).map_err(|e| format!("enrollment at {}: {e}", dir.display()))
    };
    let server = match command {
        "init" | "id" => {
            println!("{}", load_identity(command == "init")?.public());
            return Ok(());
        }
        "pair" | "unpair" => {
            let name = options.get_one::<String>("name").expect("required name");
            let id = if command == "pair" {
                Some(
                    *options
                        .get_one::<EndpointId>("server-id")
                        .expect("required server ID"),
                )
            } else {
                None
            };
            let dir = store_path()?;
            return enrollment::update(&dir, name, id)
                .map_err(|e| format!("enrollment at {}: {e}", dir.display()));
        }
        "list" => {
            for (name, id) in list()? {
                println!("{name}\t{id}");
            }
            return Ok(());
        }
        "ping" => {
            let target = options
                .get_one::<String>("name-or-server-id")
                .expect("required target");
            match target.parse::<EndpointId>() {
                Ok(id) => id,
                Err(_) => {
                    enrollment::validate_name(target)?;
                    *list()?
                        .get(target)
                        .ok_or_else(|| enrollment::unknown(target))?
                }
            }
        }
        _ => unreachable!("Clap only accepts declared commands"),
    };
    let key = load_identity(false)?;
    let direct = options.get_one::<SocketAddr>("direct-addr").copied();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "cannot start network runtime")?
        .block_on(run_ping(key, server, direct))
}

async fn run_ping(
    key: SecretKey,
    server: EndpointId,
    direct: Option<SocketAddr>,
) -> Result<(), String> {
    let (builder, addr) = match direct {
        Some(addr) => {
            let mut builder = Endpoint::builder(presets::Minimal);
            // Keep loopback-only qualification inside the local interface, including
            // in Darwin package sandboxes that restrict wildcard binds.
            if addr.ip().is_loopback() {
                let local = if addr.is_ipv4() {
                    "127.0.0.1:0"
                } else {
                    "[::1]:0"
                };
                builder = builder
                    .clear_ip_transports()
                    .bind_addr(local)
                    .map_err(|_| "invalid loopback bind address")?;
            }
            (builder, EndpointAddr::new(server).with_ip_addr(addr))
        }
        None => (Endpoint::builder(presets::N0), server.into()),
    };
    let ep = bind(builder, key).await?;
    let result = async {
        let conn = network::connect(&ep, addr, CONNECT).await?;
        println!("Connected. Authenticated server {server}");
        let response = network::ping(&conn, REQUEST).await;
        if response.is_ok() {
            println!("Received Pong.");
            if let Some(path) = conn.paths().iter().find(|p| p.is_selected()) {
                if path.is_ip() {
                    println!("Current path: direct");
                }
                if path.is_relay() {
                    println!("Current path: relay");
                }
            }
        }
        conn.close(0u32.into(), b"");
        response.map_err(|e| {
            format!("No valid Pong: {e}. Check client authorization and daemon availability")
        })
    }
    .await;
    ep.close().await;
    result
}
