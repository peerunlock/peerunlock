//! Connection admission, client authorization and request handling for peerunlockd.

use crate::backend::Backend;
use iroh::{
    Endpoint, EndpointId,
    endpoint::{Connection, Incoming},
};
use peerunlock_core::network::{CONNECT, REQUEST, receive_request, verified_peer_group};
use peerunlock_protocol::{DENIED, INVALID_EXCHANGE, Message, UnlockRequest, UnlockResult};
use std::{
    collections::HashSet,
    future::{Future, IntoFuture},
    sync::Arc,
};
use tokio::{
    sync::watch,
    task::JoinSet,
    time::{Instant, timeout, timeout_at},
};

const CONNECTIONS: usize = 32;
const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

async fn handle(
    incoming: Incoming,
    allowed: Arc<HashSet<EndpointId>>,
    backend: Backend,
    mut stopping: watch::Receiver<bool>,
) {
    // Await the full handshake. Never call into_0rtt or accept a stream before authorization.
    let handshake = tokio::select! {
        biased;
        _ = stopping.changed() => return,
        result = timeout(CONNECT, incoming.into_future()) => result,
    };
    let Ok(Ok(conn)) = handshake else {
        return;
    };
    if !allowed.contains(&conn.remote_id()) || verified_peer_group(&conn).is_none() {
        conn.close(DENIED.into(), b"");
        return;
    }
    conn.set_max_concurrent_bi_streams(1u32.into());
    if exchange(&conn, &backend, stopping).await.is_err() {
        conn.close(INVALID_EXCHANGE.into(), b"");
    }
}

async fn exchange(
    conn: &Connection,
    backend: &Backend,
    mut stopping: watch::Receiver<bool>,
) -> Result<(), &'static str> {
    let request_deadline = Instant::now() + REQUEST;
    let incoming = timeout_at(request_deadline, async {
        let (send, mut recv) = conn.accept_bi().await.map_err(|_| "stream unavailable")?;
        let payload = receive_request(&mut recv)
            .await
            .map_err(|_| "invalid request frame")?;
        Ok::<_, &'static str>((send, payload))
    });
    let (mut send, payload) = tokio::select! {
        biased;
        _ = stopping.changed() => return Err("shutting down"),
        result = incoming => result.map_err(|_| "request timed out")??,
    };

    let (response, deadline) = if let Some(request) = UnlockRequest::decode_payload(payload.bytes())
    {
        let submission = {
            // Serialize the shutdown cutoff with synchronous local acceptance.
            // Drop the watch read guard before awaiting the result.
            let stopped = stopping.borrow();
            if *stopped {
                return Err("shutting down");
            }
            backend.accept(request.id, request.passphrase())
        };
        drop(payload);
        let result = timeout(submission.deadline(), submission.result())
            .await
            .unwrap_or(UnlockResult::Unknown);
        (Message::UnlockResult(result), Instant::now() + REQUEST)
    } else {
        let response = match Message::decode_payload(payload.bytes()) {
            Some(Message::Ping) => Message::Pong,
            Some(Message::StatusRequest) => Message::StatusResponse(backend.status()),
            _ => return Err("invalid request"),
        };
        (response, request_deadline)
    };

    timeout_at(deadline, async {
        send.write_all(&response.frame())
            .await
            .map_err(|_| "write failed")?;
        send.finish().map_err(|_| "finish failed")?;
        // Closing immediately after finish could discard the queued response.
        conn.closed().await;
        Ok(())
    })
    .await
    .map_err(|_| "response timed out")?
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
    let (shutdown_admission, stopping) = watch::channel(false);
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
                else { workers.spawn(handle(incoming, allowed.clone(), backend.clone(), stopping.clone())); }
            }
        }
    }
    shutdown_admission.send_replace(true);
    let deadline = Instant::now() + SHUTDOWN_GRACE;
    while let Ok(Some(worker)) = timeout_at(deadline, workers.join_next()).await {
        worker.map_err(|_| "connection worker terminated unexpectedly")?;
    }
    workers.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests;
