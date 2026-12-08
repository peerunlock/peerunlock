use iroh::{Endpoint, EndpointAddr, SecretKey, endpoint::presets};
use peerunlock_core::network::{CONNECT, REQUEST, bind, receive};
use peerunlock_protocol::{ALPN, Message, Status};
use tokio::time::timeout;

async fn local() -> Endpoint {
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .alpns(vec![ALPN.to_vec()]);
    bind(builder, SecretKey::generate()).await.unwrap()
}

#[tokio::test]
async fn shared_endpoint_offers_only_relay_v3() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    use tokio::net::TcpListener;

    // Dial a peer-supplied relay. An empty home relay map keeps latency probes
    // off the listener so its only request is the WebSocket upgrade.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url: iroh::RelayUrl = format!("http://{}", listener.local_addr().unwrap())
        .parse()
        .unwrap();
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::empty()));
    let endpoint = bind(builder, SecretKey::generate()).await.unwrap();
    let peer = EndpointAddr::new(SecretKey::generate().public()).with_relay_url(url);
    let offer = async {
        let (socket, _) = listener.accept().await.unwrap();
        let mut headers = BufReader::new(socket.take(4096)).lines();
        let mut protocols = Vec::new();
        loop {
            let line = headers
                .next_line()
                .await
                .unwrap()
                .expect("complete headers");
            if line.is_empty() {
                return protocols;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("sec-websocket-protocol")
            {
                protocols.push(value.trim().to_owned());
            }
        }
    };
    let protocols = tokio::select! {
        result = timeout(CONNECT, offer) => result.unwrap(),
        result = endpoint.connect(peer, ALPN) => panic!("unexpected dial result: {result:?}"),
    };
    assert_eq!(protocols, ["iroh-relay-v3"]);
    endpoint.close().await;
}

fn cli(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_peerunlock"))
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env("TOKIO_WORKER_THREADS", "2")
        .args(args)
        .output()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_dials_the_enrolled_or_explicit_id_at_the_supplied_address() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let cli = |args: &[&str]| cli(&home, args);
    let init = cli(&["init"]);
    assert!(init.status.success());
    let client_id = String::from_utf8(init.stdout)
        .unwrap()
        .trim()
        .parse::<iroh::EndpointId>()
        .unwrap();

    let server = local().await;
    let id = server.id().to_string();
    let addr = server.bound_sockets()[0].to_string();
    let responder = tokio::spawn(async move {
        for _ in 0..2 {
            let conn = server.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), client_id);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            assert_eq!(receive(&mut recv).await.unwrap(), Message::Ping);
            send.write_all(&Message::Pong.frame()).await.unwrap();
            send.finish().unwrap();
            conn.closed().await;
        }
    });
    assert!(cli(&["pair", "home", &id]).status.success());
    // A different listener at a supplied address must never authenticate as "home".
    let other = local().await;
    let other_addr = other.bound_sockets()[0].to_string();
    let listener = tokio::spawn(async move {
        if let Ok(conn) = other.accept().await.unwrap().await {
            conn.close(0u32.into(), b"");
        }
    });
    let mismatch = cli(&["ping", "home", "--direct-addr", &other_addr]);
    assert!(!mismatch.status.success() && mismatch.stdout.is_empty());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("authenticated connection failed"));
    listener.abort();

    for target in ["home", &id] {
        // An explicit identity must work even with unusable enrollment data.
        if target == id {
            std::fs::write(
                home.join(".config/peerunlock/enrollment/servers.tsv"),
                b"invalid",
            )
            .unwrap();
        }
        let output = cli(&["ping", target, "--direct-addr", &addr]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(&format!("Authenticated server {id}")));
        assert!(text.contains("Received Pong."));
    }
    timeout(REQUEST, responder).await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_status_targets_order_and_exit_codes() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let cli = |args: &[&str]| cli(&home, args);
    let empty = cli(&["status"]);
    assert!(empty.status.success());
    assert_eq!(empty.stdout, b"No enrolled servers.\n");
    let missing = cli(&["status", "unknown"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("unknown server 'unknown'"));
    assert!(!home.join(".config").exists());
    assert_eq!(cli(&["status", "a", "b"]).status.code(), Some(2));

    let client_id = String::from_utf8(cli(&["init"]).stdout)
        .unwrap()
        .trim()
        .parse::<iroh::EndpointId>()
        .unwrap();
    let server = local().await;
    let id = server.id().to_string();
    let addr = server.bound_sockets()[0].to_string();
    let responder = tokio::spawn(async move {
        loop {
            let Ok(conn) = server.accept().await.unwrap().await else {
                continue;
            };
            assert_eq!(conn.remote_id(), client_id);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
            send.write_all(&Message::StatusResponse(Status::Awaiting([7; 16])).frame())
                .await
                .unwrap();
            send.finish().unwrap();
            conn.closed().await;
        }
    });
    assert!(cli(&["pair", "z-last", &id]).status.success());
    let wrong_id = SecretKey::generate().public().to_string();
    assert!(cli(&["pair", "a-first", &wrong_id]).status.success());
    let store = home.join(".config/peerunlock/enrollment/servers.tsv");
    let saved = std::fs::read(&store).unwrap();
    let partial = cli(&["status", "--direct-addr", &addr]);
    assert_eq!(partial.status.code(), Some(3));
    assert_eq!(
        String::from_utf8(partial.stdout).unwrap(),
        "a-first\tserver identity verification failed\t-\nz-last\tawaiting unlock\tdirect\n"
    );
    assert!(partial.stderr.is_empty());
    assert_eq!(std::fs::read(&store).unwrap(), saved);
    for (target, args) in [
        ("z-last", vec!["status", "z-last", "--direct-addr", &addr]),
        (
            id.as_str(),
            vec![
                "--enrollment-dir",
                "/dev/null",
                "status",
                &id,
                "--direct-addr",
                &addr,
            ],
        ),
    ] {
        let output = cli(&args);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            output.stdout,
            format!("{target}\tawaiting unlock\tdirect\n").as_bytes()
        );
        assert!(output.stderr.is_empty());
    }
    assert_eq!(
        cli(&["status", "a-first", "--direct-addr", &addr])
            .status
            .code(),
        Some(1)
    );
    responder.abort();
}

#[tokio::test]
async fn batch_reaches_independent_servers_despite_unreachable_pin() {
    use iroh::address_lookup::memory::MemoryLookup;
    use peerunlock_client::QueryError;
    use std::collections::BTreeMap;

    async fn respond(ep: Endpoint, client: iroh::EndpointId, status: Status) {
        for _ in 0..3 {
            let conn = ep.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), client);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
            send.write_all(&Message::StatusResponse(status).frame())
                .await
                .unwrap();
            send.finish().unwrap();
            conn.closed().await;
        }
    }

    let (one, two) = tokio::join!(local(), local());
    let lookup = MemoryLookup::new();
    lookup.add_endpoint_info(EndpointAddr::new(one.id()).with_ip_addr(one.bound_sockets()[0]));
    lookup.add_endpoint_info(EndpointAddr::new(two.id()).with_ip_addr(two.bound_sockets()[0]));
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .address_lookup(lookup);
    let client = bind(builder, SecretKey::generate()).await.unwrap();
    let mut targets = BTreeMap::from([("absent".into(), SecretKey::generate().public())]);
    // More aliases than worker slots exercises refilling the batch.
    for i in 0..6 {
        targets.insert(
            format!("host-{i}"),
            if i % 2 == 0 { one.id() } else { two.id() },
        );
    }
    let (results, (), ()) = timeout(CONNECT + REQUEST, async {
        tokio::join!(
            peerunlock::network::statuses(&client, targets, None),
            respond(one, client.id(), Status::Unavailable),
            respond(two, client.id(), Status::NotAwaiting),
        )
    })
    .await
    .unwrap();
    let results = results.unwrap();
    assert_eq!(results.len(), 7);
    assert!(matches!(
        results["absent"],
        Err(QueryError::Unreachable | QueryError::TimedOut)
    ));
    for i in 0..6 {
        let observation = results[&format!("host-{i}")].as_ref().unwrap();
        assert_eq!(
            observation.status,
            if i % 2 == 0 {
                Status::Unavailable
            } else {
                Status::NotAwaiting
            }
        );
    }
}
