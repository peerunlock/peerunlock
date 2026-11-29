use std::time::Duration;

use iroh::{Endpoint, EndpointAddr, SecretKey, endpoint::presets};
use peerunlock::network::{QueryError, connect, ping, status};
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
async fn bounded_connect_and_ping_waits() {
    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    // Hold the handshake in the accept queue, then let it proceed on a fresh connection.
    let short = Duration::from_millis(100);
    assert_eq!(
        connect(&client, addr, short).await.unwrap_err(),
        QueryError::TimedOut
    );
    let (client, server) = tokio::join!(local(), local());
    let (conn, incoming) = tokio::join!(
        connect(
            &client,
            EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]),
            CONNECT
        ),
        async {
            timeout(CONNECT, async {
                server.accept().await.unwrap().await.unwrap()
            })
            .await
            .unwrap()
        }
    );
    let conn = conn.unwrap();
    assert!(timeout(short, conn.open_bi()).await.is_err());
    incoming.set_max_concurrent_bi_streams(1u32.into());
    assert_eq!(ping(&conn, short).await, Err(QueryError::TimedOut));
    drop(incoming);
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

#[tokio::test]
async fn status_requires_a_complete_supported_response_and_fin() {
    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    use QueryError::{InvalidResponse, TimedOut};
    let frames = [
        (vec![0xff; 4], false, InvalidResponse),
        (vec![0, 0, 0, 0], true, InvalidResponse),
        (vec![0, 0, 0], true, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3], true, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3, 0xff], true, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3, 1, 0], true, InvalidResponse),
        (Message::Pong.frame(), true, InvalidResponse),
        (
            Message::StatusResponse(Status::NotAwaiting).frame(),
            false,
            TimedOut,
        ),
    ];
    for (frame, finish, expected_error) in frames {
        let (conn, incoming) = tokio::join!(connect(&client, addr.clone(), CONNECT), async {
            server.accept().await.unwrap().await.unwrap()
        },);
        let conn = conn.unwrap();
        incoming.set_max_concurrent_bi_streams(1u32.into());
        let (_, result) = tokio::join!(
            async {
                let (mut send, mut recv) = incoming.accept_bi().await.unwrap();
                assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
                send.write_all(&frame).await.unwrap();
                if finish {
                    send.finish().unwrap();
                }
                incoming.closed().await;
            },
            async {
                let limit = if finish {
                    REQUEST
                } else {
                    Duration::from_millis(300)
                };
                let result = status(&conn, limit).await;
                conn.close(0u32.into(), b"");
                result
            }
        );
        assert_eq!(result, Err(expected_error));
    }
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
async fn inconclusive_submission_response_is_unknown_and_never_retried() {
    use peerunlock::{
        network::{OutcomeUnknown, SubmissionConnection},
        secret::Passphrase,
    };
    use peerunlock_core::network::receive_request;
    use peerunlock_protocol::{UnlockRequest, UnlockResult};
    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    let id = [7; 16];
    let disposable = [b'x'; 255];
    for (response, fin) in [
        (Message::Pong.frame(), true),
        (vec![0, 0, 0, 3, 0x82, 5, 10], true),
        (vec![0, 0, 0, 3, 0x82, 5, 0, 0], true),
        (vec![0, 0, 0, 3, 0x82, 5], true),
        (vec![0xff; 4], true),
        (Message::UnlockResult(UnlockResult::Unlocked).frame(), false),
    ] {
        let (result, ()) = tokio::join!(
            async {
                let conn = SubmissionConnection::open(&client, addr.clone())
                    .await
                    .unwrap();
                conn.submit(id, Passphrase::new(disposable.to_vec().into()).unwrap())
                    .await
            },
            async {
                let conn = server.accept().await.unwrap().await.unwrap();
                conn.set_max_concurrent_bi_streams(1u32.into());
                let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                let payload = receive_request(&mut recv).await.unwrap();
                assert_eq!(payload.bytes().len(), 278);
                let request = UnlockRequest::decode_payload(payload.bytes()).unwrap();
                assert_eq!(request.id, id);
                assert!(request.passphrase() == disposable);
                send.write_all(&response).await.unwrap();
                if fin {
                    send.finish().unwrap();
                }
                timeout(
                    peerunlock_core::network::RESULT_WAIT + REQUEST,
                    conn.closed(),
                )
                .await
                .unwrap();
            }
        );
        assert_eq!(result, Err(OutcomeUnknown));
    }
}
