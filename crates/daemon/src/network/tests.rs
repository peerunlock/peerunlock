//! Real QUIC endpoints on loopback. No relay or address lookup services.
use super::*;
use iroh::{
    EndpointAddr, SecretKey,
    endpoint::{ConnectError, ConnectingError, ConnectionError, TransportErrorCode, presets},
};
use peerunlock::network::{connect, ping};
use peerunlock_core::network::bind;
use peerunlock_protocol::ALPN;
use std::time::Duration;
use tokio::sync::oneshot;

async fn local(server: bool) -> Endpoint {
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap();
    let builder = if server {
        builder.alpns(vec![ALPN.to_vec()])
    } else {
        builder
    };
    bind(builder, SecretKey::generate()).await.unwrap()
}

fn address(server: &Endpoint) -> EndpointAddr {
    EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0])
}

fn start(
    server: &Endpoint,
    peers: &[EndpointId],
) -> (oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    let (stop, stopped) = oneshot::channel();
    let ep = server.clone();
    let allowed = peers.iter().copied().collect();
    let task = tokio::spawn(async move {
        serve(&ep, allowed, async { stopped.await.unwrap() })
            .await
            .unwrap();
        ep.close().await;
    });
    (stop, task)
}

async fn exchange(client: &Endpoint, server: &Endpoint) {
    let conn = connect(client, address(server), CONNECT).await.unwrap();
    assert_eq!(conn.remote_id(), server.id());
    ping(&conn, REQUEST).await.unwrap();
    conn.close(0u32.into(), b"");
}

#[tokio::test]
async fn authorized_concurrent_repeated_and_shutdown_with_pending_request() {
    let (a, b, server) = tokio::join!(local(false), local(false), local(true));
    let (stop, task) = start(&server, &[a.id(), b.id()]);
    for _ in 0..2 {
        tokio::join!(exchange(&a, &server), exchange(&b, &server));
    }
    let pending = connect(&a, address(&server), CONNECT).await.unwrap();
    stop.send(()).unwrap();
    timeout(REQUEST, task).await.unwrap().unwrap();
    timeout(REQUEST, pending.closed()).await.unwrap();
}

#[tokio::test]
async fn unauthorized_peer_and_wrong_request_receive_no_pong() {
    let (client, other, server) = tokio::join!(local(false), local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let denied = connect(&other, address(&server), CONNECT).await.unwrap();
    assert!(ping(&denied, REQUEST).await.is_err());
    assert!(
        matches!(denied.closed().await, iroh::endpoint::ConnectionError::ApplicationClosed(reason) if reason.error_code == 1u32.into() && reason.reason.is_empty())
    );

    for invalid in [
        Message::Pong.frame().to_vec(),
        vec![0xff; 4],
        vec![0, 0, 0, 1],
        vec![0, 0, 0, 1, 0, 0],
    ] {
        let conn = connect(&client, address(&server), CONNECT).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        send.write_all(&invalid).await.unwrap();
        send.finish().unwrap();
        assert!(
            timeout(REQUEST, expect(&mut recv, Message::Pong))
                .await
                .unwrap()
                .is_err()
        );
    }
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn correct_address_cannot_replace_expected_identity() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let mut wrong = address(&server);
    wrong.id = SecretKey::generate().public();
    assert!(
        connect(&client, wrong, Duration::from_secs(2))
            .await
            .is_err()
    );
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn incomplete_request_expires_without_pong() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let conn = connect(&client, address(&server), CONNECT).await.unwrap();
    let (mut send, mut recv) = conn.open_bi().await.unwrap();
    send.write_all(&Message::Ping.frame()).await.unwrap();
    // Hold FIN. A complete payload alone must never elicit a response.
    let read = timeout(REQUEST + Duration::from_secs(2), recv.read(&mut [0]))
        .await
        .unwrap();
    assert!(!matches!(read, Ok(Some(_))));
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn full_worker_pool_refuses_connections_then_recovers() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    // Each authorized Ping has received a Pong, but its worker is still waiting
    // for the client to close. Start them together within the exchange deadline.
    let mut dials = JoinSet::new();
    for _ in 0..CONNECTIONS {
        let client = client.clone();
        let addr = address(&server);
        dials.spawn(async move {
            let conn = connect(&client, addr, CONNECT).await.unwrap();
            ping(&conn, REQUEST).await.unwrap();
            conn
        });
    }
    let held = dials.join_all().await;
    let error = timeout(REQUEST, client.connect(address(&server), ALPN))
        .await
        .unwrap()
        .unwrap_err();
    let ConnectError::Connecting {
        source:
            ConnectingError::ConnectionError {
                source: ConnectionError::ConnectionClosed(close),
                ..
            },
        ..
    } = error
    else {
        panic!("expected QUIC connection refusal, got {error}")
    };
    assert_eq!(close.error_code, TransportErrorCode::CONNECTION_REFUSED);
    assert!(held.iter().all(|conn| conn.close_reason().is_none()));

    for conn in held {
        conn.close(0u32.into(), b"");
    }
    // Close notifications and completed workers are reaped asynchronously.
    timeout(CONNECT, async {
        loop {
            if let Ok(conn) = connect(&client, address(&server), REQUEST).await {
                ping(&conn, REQUEST).await.unwrap();
                conn.close(0u32.into(), b"");
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    stop.send(()).unwrap();
    task.await.unwrap();
}
