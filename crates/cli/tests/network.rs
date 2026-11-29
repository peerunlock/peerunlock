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
