//! Authenticated dialing and one request/response exchange per connection.

use std::{collections::BTreeMap, net::SocketAddr, time::Duration};

use iroh::{
    Endpoint, EndpointAddr, EndpointId, SecretKey,
    endpoint::{
        AuthenticationError, ConnectError, ConnectWithOptsError, ConnectingError, Connection,
        ConnectionError, RecvStream, SendStream, TransportErrorCode, presets,
    },
};
use peerunlock_core::network::{
    CONNECT, FrameError, REQUEST, RESULT_WAIT, bind, receive, verified_peer_group,
};
use peerunlock_protocol::{ALPN, DENIED, Message, Status, UnlockResult};
use tokio::{task::JoinSet, time::timeout};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryError {
    TimedOut,
    Unreachable,
    IdentityVerification,
    KeyExchange,
    ConnectionFailed,
    Unauthorized,
    InvalidResponse,
    Interrupted,
}

pub async fn endpoint(
    key: SecretKey,
    direct: Option<SocketAddr>,
) -> Result<Endpoint, &'static str> {
    let builder = match direct {
        None => Endpoint::builder(presets::N0),
        Some(addr) => {
            let mut builder = Endpoint::builder(presets::Minimal);
            // Loopback qualification also runs in Darwin package sandboxes.
            if addr.ip().is_loopback() {
                let local = if addr.is_ipv4() {
                    "127.0.0.1:0"
                } else {
                    "[::1]:0"
                };
                builder = builder
                    .clear_ip_transports()
                    .bind_addr(local)
                    .map_err(|_| "invalid loopback bind address")?;
            }
            builder
        }
    };
    bind(builder, key).await
}

pub fn address(server: EndpointId, direct: Option<SocketAddr>) -> EndpointAddr {
    let addr = EndpointAddr::new(server);
    match direct {
        Some(ip) => addr.with_ip_addr(ip),
        None => addr,
    }
}

fn connect_error(error: ConnectError) -> QueryError {
    match error {
        ConnectError::Connect {
            source: ConnectWithOptsError::NoAddress { .. },
            ..
        } => QueryError::Unreachable,
        ConnectError::Connecting {
            source:
                ConnectingError::HandshakeFailure {
                    source: AuthenticationError::RemoteId { .. },
                    ..
                },
            ..
        } => QueryError::IdentityVerification,
        ConnectError::Connecting {
            source: ConnectingError::ConnectionError { source, .. },
            ..
        }
        | ConnectError::Connection { source, .. } => match source {
            ConnectionError::TimedOut => QueryError::TimedOut,
            // Locally generated TLS bad_certificate or unknown_ca (Iroh's pin check).
            ConnectionError::TransportError(e)
                if e.code == TransportErrorCode::crypto(42)
                    || e.code == TransportErrorCode::crypto(48) =>
            {
                QueryError::IdentityVerification
            }
            ConnectionError::ConnectionClosed(close)
                if close.error_code == TransportErrorCode::crypto(120) =>
            {
                QueryError::InvalidResponse
            }
            ConnectionError::Reset => QueryError::Unreachable,
            ConnectionError::ConnectionClosed(close)
                if close.error_code == TransportErrorCode::CONNECTION_REFUSED =>
            {
                QueryError::Unreachable
            }
            _ => QueryError::ConnectionFailed,
        },
        _ => QueryError::ConnectionFailed,
    }
}

/// Application operations take a connection whose pin and group were checked.
#[derive(Debug)]
pub struct PeerConnection {
    conn: Connection,
    group: &'static str,
}

impl std::ops::Deref for PeerConnection {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.conn
    }
}

pub async fn connect(
    ep: &Endpoint,
    addr: EndpointAddr,
    limit: Duration,
) -> Result<PeerConnection, QueryError> {
    // Iroh uses addr.id as the expected TLS identity even for a numeric routing hint.
    let conn = timeout(limit, ep.connect(addr, ALPN))
        .await
        .map_err(|_| QueryError::TimedOut)?
        .map_err(connect_error)?;
    let Some(group) = verified_peer_group(&conn) else {
        conn.close(0u32.into(), b"");
        return Err(QueryError::KeyExchange);
    };
    Ok(PeerConnection { conn, group })
}

pub fn current_path(conn: &Connection) -> Option<&'static str> {
    let paths = conn.paths();
    let path = paths.iter().find(|p| p.is_selected())?;
    if path.is_ip() {
        Some("direct")
    } else if path.is_relay() {
        Some("relay")
    } else {
        None
    }
}

async fn open_stream(conn: &PeerConnection) -> Result<(SendStream, RecvStream), QueryError> {
    conn.open_bi().await.map_err(|error| match error {
        // Denial closes the connection before the daemon grants stream credit.
        ConnectionError::ApplicationClosed(close)
            if close.error_code == DENIED.into() && close.reason.is_empty() =>
        {
            QueryError::Unauthorized
        }
        _ => QueryError::Interrupted,
    })
}

async fn exchange(
    conn: &PeerConnection,
    request: Message,
    limit: Duration,
) -> Result<Message, QueryError> {
    timeout(limit, async {
        let (mut send, mut recv) = open_stream(conn).await?;
        send.write_all(&request.frame())
            .await
            .map_err(|_| QueryError::Interrupted)?;
        send.finish().map_err(|_| QueryError::Interrupted)?;
        receive(&mut recv).await.map_err(|e| match e {
            FrameError::Invalid => QueryError::InvalidResponse,
            FrameError::Interrupted => QueryError::Interrupted,
        })
    })
    .await
    .map_err(|_| QueryError::TimedOut)?
}

pub async fn ping(conn: &PeerConnection, limit: Duration) -> Result<(), QueryError> {
    match exchange(conn, Message::Ping, limit).await? {
        Message::Pong => Ok(()),
        _ => Err(QueryError::InvalidResponse),
    }
}

pub async fn status(conn: &PeerConnection, limit: Duration) -> Result<Status, QueryError> {
    match exchange(conn, Message::StatusRequest, limit).await? {
        Message::StatusResponse(status) => Ok(status),
        _ => Err(QueryError::InvalidResponse),
    }
}

pub struct Observation {
    pub server: EndpointId,
    pub group: &'static str,
    pub status: Status,
    pub path: Option<&'static str>,
}

pub async fn query(ep: &Endpoint, addr: EndpointAddr) -> Result<Observation, QueryError> {
    let conn = connect(ep, addr, CONNECT).await?;
    let result = status(&conn, REQUEST).await.map(|status| Observation {
        server: conn.remote_id(),
        group: conn.group,
        status,
        path: current_path(&conn),
    });
    conn.close(0u32.into(), b"");
    result
}

pub async fn statuses(
    ep: &Endpoint,
    targets: BTreeMap<String, EndpointId>,
    direct: Option<SocketAddr>,
) -> Result<BTreeMap<String, Result<Observation, QueryError>>, &'static str> {
    const CONCURRENT: usize = 4;
    let mut targets = targets.into_iter();
    let mut workers = JoinSet::new();
    let mut results = BTreeMap::new();
    loop {
        while workers.len() < CONCURRENT {
            let Some((name, server)) = targets.next() else {
                break;
            };
            let ep = ep.clone();
            workers.spawn(async move { (name, query(&ep, address(server, direct)).await) });
        }
        let Some(result) = workers.join_next().await else {
            break;
        };
        let (name, observation) = result.map_err(|_| "status worker terminated unexpectedly")?;
        results.insert(name, observation);
    }
    Ok(results)
}

/// A second, fully authenticated connection with an authorized stream. No
/// application bytes have been written. Consuming self prevents a second send.
pub struct SubmissionConnection {
    conn: PeerConnection,
    send: SendStream,
    recv: RecvStream,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OutcomeUnknown;

impl SubmissionConnection {
    pub fn group(&self) -> &'static str {
        self.conn.group
    }

    pub async fn open(ep: &Endpoint, addr: EndpointAddr) -> Result<Self, QueryError> {
        let conn = connect(ep, addr, CONNECT).await?;
        let (send, recv) = timeout(REQUEST, open_stream(&conn))
            .await
            .map_err(|_| QueryError::TimedOut)??;
        Ok(Self { conn, send, recv })
    }

    pub async fn submit(
        self,
        id: [u8; 16],
        secret: crate::secret::Passphrase,
    ) -> Result<UnlockResult, OutcomeUnknown> {
        self.submit_with_result_wait(id, secret, RESULT_WAIT).await
    }

    async fn submit_with_result_wait(
        mut self,
        id: [u8; 16],
        secret: crate::secret::Passphrase,
        result_wait: Duration,
    ) -> Result<UnlockResult, OutcomeUnknown> {
        let write = timeout(REQUEST, async {
            let frame = secret.into_frame(id);
            self.send.write_all(frame.bytes()).await.ok()?;
            self.send.finish().ok()
        })
        .await;
        let result = if matches!(write, Ok(Some(()))) {
            match timeout(result_wait, receive(&mut self.recv)).await {
                Ok(Ok(Message::UnlockResult(result))) => Ok(result),
                _ => Err(OutcomeUnknown),
            }
        } else {
            Err(OutcomeUnknown)
        };
        self.conn.close(0u32.into(), b"");
        result
    }
}

#[cfg(test)]
mod tests;
