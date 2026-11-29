use std::time::Duration;

use iroh::{Endpoint, EndpointAddr, SecretKey, endpoint::presets};
use peerunlock::network::{connect, ping};
use peerunlock_core::network::{CONNECT, bind};
use peerunlock_protocol::ALPN;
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
    assert!(
        connect(&client, addr, short)
            .await
            .unwrap_err()
            .contains("timed out")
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
    assert_eq!(ping(&conn, short).await, Err("Ping timed out"));
    drop(incoming);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_dials_the_enrolled_or_explicit_id_at_the_supplied_address() {
    use peerunlock_core::network::{REQUEST, expect};
    use peerunlock_protocol::Message;
    use std::process::Command;

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_peerunlock"))
            .env("HOME", &home)
            .env_remove("XDG_CONFIG_HOME")
            .env("TOKIO_WORKER_THREADS", "2")
            .args(args)
            .output()
            .unwrap()
    };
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
            expect(&mut recv, Message::Ping).await.unwrap();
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
