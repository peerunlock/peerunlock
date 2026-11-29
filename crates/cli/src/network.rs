//! Authenticated dialing and Ping for the PeerUnlock client.

use std::time::Duration;

use iroh::{Endpoint, EndpointAddr, endpoint::Connection};
use peerunlock_core::network::expect;
use peerunlock_protocol::{ALPN, Message};
use tokio::time::timeout;

pub async fn connect(
    ep: &Endpoint,
    addr: EndpointAddr,
    limit: Duration,
) -> Result<Connection, &'static str> {
    // Iroh uses addr.id as the expected TLS identity even when lookup supplies addresses.
    timeout(limit, ep.connect(addr, ALPN))
        .await
        .map_err(|_| "connection timed out; check server ID, network and daemon availability")?
        .map_err(|_| "authenticated connection failed; verify the server ID, daemon and network")
}

pub async fn ping(conn: &Connection, limit: Duration) -> Result<(), &'static str> {
    timeout(limit, async {
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|_| "cannot open request stream")?;
        send.write_all(&Message::Ping.frame())
            .await
            .map_err(|_| "cannot send Ping")?;
        send.finish().map_err(|_| "cannot finish Ping")?;
        expect(&mut recv, Message::Pong).await
    })
    .await
    .map_err(|_| "Ping timed out")?
}
