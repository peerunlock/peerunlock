//! Connection admission, client authorization and request handling for peerunlockd.

use crate::backend::Backend;
use iroh::{Endpoint, EndpointId, endpoint::Incoming};
use peerunlock_core::network::{CONNECT, REQUEST, receive};
use peerunlock_protocol::{DENIED, INVALID_EXCHANGE, Message};
use std::{
    collections::HashSet,
    future::{Future, IntoFuture},
    sync::Arc,
};
use tokio::{task::JoinSet, time::timeout};

const CONNECTIONS: usize = 32;

async fn handle(incoming: Incoming, allowed: Arc<HashSet<EndpointId>>, backend: Backend) {
    // Await the full handshake. Never call into_0rtt or accept a stream before authorization.
    let Ok(Ok(conn)) = timeout(CONNECT, incoming.into_future()).await else {
        return;
    };
    if !allowed.contains(&conn.remote_id()) {
        conn.close(DENIED.into(), b"");
        return;
    }
    conn.set_max_concurrent_bi_streams(1u32.into());
    let outcome = timeout(REQUEST, async {
        let (mut send, mut recv) = conn.accept_bi().await.map_err(|_| "stream unavailable")?;
        let response = match receive(&mut recv).await {
            Ok(Message::Ping) => Message::Pong,
            Ok(Message::StatusRequest) => Message::StatusResponse(backend.status()),
            _ => return Err("invalid request"),
        };
        send.write_all(&response.frame())
            .await
            .map_err(|_| "write failed")?;
        send.finish().map_err(|_| "finish failed")?;
        // Closing immediately after finish could discard the queued response.
        conn.closed().await;
        Ok::<(), &'static str>(())
    })
    .await;
    if !matches!(outcome, Ok(Ok(()))) {
        conn.close(INVALID_EXCHANGE.into(), b"");
    }
}

pub(super) async fn serve(
    ep: &Endpoint,
    allowed: HashSet<EndpointId>,
    backend: Backend,
    shutdown: impl Future<Output = ()>,
) -> Result<(), &'static str> {
    if allowed.is_empty() {
        return Err("at least one authorized peer is required");
    }
    let allowed = Arc::new(allowed);
    let mut workers = JoinSet::new();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            biased;
            _ = &mut shutdown => break,
            Some(result) = workers.join_next(), if !workers.is_empty() => {
                if result.is_err() { return Err("connection worker terminated unexpectedly"); }
            }
            incoming = ep.accept() => {
                let incoming = incoming.ok_or("endpoint closed unexpectedly")?;
                if workers.len() >= CONNECTIONS { incoming.refuse(); }
                else { workers.spawn(handle(incoming, allowed.clone(), backend.clone())); }
            }
        }
    }
    workers.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests;
