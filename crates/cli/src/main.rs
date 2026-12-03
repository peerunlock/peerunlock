mod enrollment;
mod terminal;

use std::{collections::BTreeMap, env, net::SocketAddr, path::PathBuf, process::ExitCode};

use clap::{Arg, ArgMatches, Command, value_parser};
use iroh::{Endpoint, EndpointId, SecretKey};
use peerunlock::network;
use peerunlock_core::{
    identity,
    network::{CONNECT, REQUEST},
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
        Ok(code) => code,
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
    let direct = Arg::new("direct-addr")
        .long("direct-addr")
        .value_name("IP:PORT")
        .value_parser(value_parser!(SocketAddr))
        .help("Dial this numeric address with public discovery and relays disabled");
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
            .arg(direct.clone()),
        Command::new("unlock")
            .about("Interactively submit a passphrase for one pending request")
            .arg(Arg::new("name-or-server-id").required(true))
            .arg(direct.clone()),
        Command::new("status")
            .about("Query one server or all enrolled servers for a pending unlock request")
            .arg(Arg::new("name-or-server-id"))
            .arg(direct),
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
        .try_get_matches()
        .unwrap_or_else(|error| {
            if error.use_stderr()
                && error
                    .get(clap::error::ContextKind::Usage)
                    .is_some_and(|usage| usage.to_string().starts_with("Usage: peerunlock unlock "))
            {
                // An accidental extra argument may be sensitive. Avoid Clap's echo.
                eprintln!("Invalid unlock arguments. See peerunlock unlock --help.");
                std::process::exit(2);
            }
            error.exit()
        })
}

fn execute() -> Result<ExitCode, String> {
    peerunlock_core::protect_process()?;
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
    let targets = match command {
        "init" | "id" => {
            println!("{}", load_identity(command == "init")?.public());
            return Ok(ExitCode::SUCCESS);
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
                .map(|()| ExitCode::SUCCESS)
                .map_err(|e| format!("enrollment at {}: {e}", dir.display()));
        }
        "list" => {
            for (name, id) in list()? {
                println!("{name}\t{id}");
            }
            return Ok(ExitCode::SUCCESS);
        }
        "ping" | "status" | "unlock" => {
            if let Some(target) = options.get_one::<String>("name-or-server-id") {
                let id = match target.parse::<EndpointId>() {
                    Ok(id) => id,
                    Err(_) => {
                        enrollment::validate_name(target)?;
                        *list()?
                            .get(target)
                            .ok_or_else(|| enrollment::unknown(target))?
                    }
                };
                BTreeMap::from([(target.clone(), id)])
            } else {
                list()?
            }
        }
        _ => unreachable!("Clap only accepts declared commands"),
    };
    if targets.is_empty() {
        println!("No enrolled servers.");
        return Ok(ExitCode::SUCCESS);
    }
    let key = load_identity(false)?;
    let direct = options.get_one::<SocketAddr>("direct-addr").copied();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "cannot start network runtime")?
        .block_on(async {
            let ep = network::endpoint(key, direct).await?;
            let result = if command == "ping" {
                let server = *targets.values().next().expect("ping requires one target");
                run_ping(&ep, server, direct)
                    .await
                    .map(|()| ExitCode::SUCCESS)
            } else if command == "unlock" {
                let server = *targets.values().next().expect("unlock requires one target");
                run_unlock(&ep, network::address(server, direct)).await
            } else {
                run_status(&ep, targets, direct).await
            };
            ep.close().await;
            result
        })
}

fn error_text(error: network::QueryError) -> &'static str {
    use network::QueryError::*;
    match error {
        TimedOut => "connection or request timed out",
        Unreachable => "unreachable",
        IdentityVerification => "server identity verification failed",
        KeyExchange => "required peer key exchange X25519MLKEM768 could not be verified",
        ConnectionFailed => "authenticated connection failed",
        Unauthorized => "unauthorized",
        InvalidResponse => "invalid or unsupported protocol response",
        Interrupted => "exchange interrupted before a valid response",
    }
}

async fn run_ping(
    ep: &Endpoint,
    server: EndpointId,
    direct: Option<SocketAddr>,
) -> Result<(), String> {
    let conn = network::connect(ep, network::address(server, direct), CONNECT).await.map_err(|e| {
        if e == network::QueryError::TimedOut {
            "connection timed out; check server ID, network and daemon availability".into()
        } else {
            format!("authenticated connection failed; verify the server ID, daemon and network ({})", error_text(e))
        }
    })?;
    println!("Connected. Authenticated server {server}");
    let response = network::ping(&conn, REQUEST).await;
    if response.is_ok() {
        println!("Received Pong.");
        if let Some(path) = network::current_path(&conn) {
            println!("Current path: {path}");
        }
    }
    conn.close(0u32.into(), b"");
    response.map_err(|e| {
        format!(
            "No valid Pong: {}. Check client authorization and daemon availability",
            error_text(e)
        )
    })
}

async fn run_status(
    ep: &Endpoint,
    targets: BTreeMap<String, EndpointId>,
    direct: Option<SocketAddr>,
) -> Result<ExitCode, String> {
    use peerunlock_protocol::Status;
    let results = network::statuses(ep, targets, direct).await?;
    let mut failures = 0;
    for (name, result) in &results {
        match result {
            Ok(observation) => {
                let state = match observation.status {
                    Status::Awaiting(_) => "awaiting unlock",
                    Status::NotAwaiting => "not awaiting unlock",
                    Status::Unavailable => "status unavailable",
                };
                println!("{name}\t{state}\t{}", observation.path.unwrap_or("-"));
            }
            Err(e) => {
                failures += 1;
                println!("{name}\t{}\t-", error_text(*e));
            }
        }
    }
    Ok(if failures == 0 {
        ExitCode::SUCCESS
    } else if failures == results.len() {
        ExitCode::FAILURE
    } else {
        ExitCode::from(3)
    })
}

async fn run_unlock(ep: &Endpoint, addr: iroh::EndpointAddr) -> Result<ExitCode, String> {
    use peerunlock_protocol::{Status, UnlockResult};
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| "cannot handle SIGINT")?;
    let mut terminate = signal(SignalKind::terminate()).map_err(|_| "cannot handle SIGTERM")?;
    let mut hangup = signal(SignalKind::hangup()).map_err(|_| "cannot handle SIGHUP")?;
    let cancelled = async {
        tokio::select! { _ = interrupt.recv() => (), _ = terminate.recv() => (), _ = hangup.recv() => () }
    };
    tokio::pin!(cancelled);

    let prepare = async {
        let observation = network::query(ep, addr.clone()).await.map_err(error_text)?;
        let id = match observation.status {
            Status::Unavailable => return Err("status unavailable"),
            Status::NotAwaiting => return Err("no eligible remote unlock request"),
            Status::Awaiting(id) => id,
        };
        let secret = terminal::prompt(observation.server).await?;
        let submission = network::SubmissionConnection::open(ep, addr)
            .await
            .map_err(error_text)?;
        Ok((submission, id, secret, observation.group))
    };
    let (submission, id, secret, status_group) = tokio::select! {
        biased;
        _ = &mut cancelled => return Err("cancelled before submission".into()),
        result = prepare => result.map_err(|reason| format!("passphrase not submitted: {reason}"))?,
    };
    let submission_group = submission.group();
    let outcome = tokio::select! {
        result = submission.submit(id, secret) => result,
        _ = cancelled => Err(network::OutcomeUnknown),
    };
    let (code, message) = match outcome {
        Ok(UnlockResult::Stale) => (4, "Stale unlock request."),
        Ok(UnlockResult::NoPending) => (4, "No eligible remote unlock request."),
        Ok(UnlockResult::Busy) => (4, "Local backend temporarily busy."),
        Ok(UnlockResult::Unavailable) => (4, "Local backend unavailable or operation failed."),
        Ok(UnlockResult::ObservedUnlocked) => (
            0,
            "Target observed unlocked. Which attempt unlocked it is unknown.",
        ),
        Ok(UnlockResult::NewRequest) => (
            7,
            "A new password request is pending. Start a fresh unlock interaction.",
        ),
        Ok(UnlockResult::UnsupportedPassphrase) => (
            4,
            "Passphrase contains a NUL byte unsupported by this backend.",
        ),
        Ok(UnlockResult::Unknown) => (
            5,
            "Unlock outcome unknown. The server could not verify the attempt.",
        ),
        Err(_) => (
            5,
            "Unlock outcome unknown. Submission was interrupted before a valid result.",
        ),
    };
    if code == 0 {
        println!(
            "Verified peer key exchange for status ({status_group}) and submission ({submission_group})."
        );
        println!("{message}");
    } else {
        eprintln!("{message}");
    }
    Ok(ExitCode::from(code))
}
