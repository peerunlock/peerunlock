use std::{env, path::PathBuf, process::ExitCode};

use clap::{Arg, Command, value_parser};
use iroh::{Endpoint, endpoint::presets};
use iroh::{EndpointId, SecretKey};
use peerunlock::network;
use peerunlock_core::{
    identity,
    network::{CONNECT, REQUEST, bind},
};

const NAME: &str = env!("CARGO_PKG_NAME");

fn default_path() -> Result<PathBuf, String> {
    let base = if let Some(config) = env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(config)
    } else {
        PathBuf::from(
            env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .ok_or("HOME is unset; supply --identity-file PATH")?,
        )
        .join(".config")
    };
    if !base.is_absolute() {
        return Err(
            "HOME/XDG_CONFIG_HOME must specify an absolute path; supply --identity-file PATH"
                .into(),
        );
    }
    Ok(base.join("peerunlock/identity.key"))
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

fn execute() -> Result<(), String> {
    let ping = Command::new("ping")
        .about("Ping an explicitly trusted server")
        .arg(
            Arg::new("server-id")
                .required(true)
                .value_parser(value_parser!(EndpointId)),
        );
    // Define the option at each level so conflicting paths across a subcommand
    // are rejected. Clap global options would silently prefer the later value.
    let file = Arg::new("identity-file")
        .long("identity-file")
        .value_name("PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Identity file (default $XDG_CONFIG_HOME/peerunlock/identity.key or $HOME/.config/peerunlock/identity.key)");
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
        .subcommand(ping.arg(file))
        .get_matches();
    let (command, options) = args.subcommand().expect("required subcommand");
    let path = match (
        args.get_one::<PathBuf>("identity-file"),
        options.get_one::<PathBuf>("identity-file"),
    ) {
        (Some(_), Some(_)) => return Err("supply --identity-file only once".into()),
        (Some(path), None) | (None, Some(path)) => path.clone(),
        (None, None) => default_path()?,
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
    let server = *options
        .get_one::<EndpointId>("server-id")
        .expect("required server");
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "cannot start network runtime")?
        .block_on(run_ping(key, server))
}

async fn run_ping(key: SecretKey, server: EndpointId) -> Result<(), String> {
    let ep = bind(Endpoint::builder(presets::N0), key).await?;
    let result = async {
        let conn = network::connect(&ep, server.into(), CONNECT).await?;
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
