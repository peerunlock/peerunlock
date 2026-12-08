//! Authenticated dialing and one request/response exchange per connection.
//!
//! Supply the persistent client key to [`Client::open`]. Derive the ID for
//! enrollment offline with [`iroh::SecretKey::public`].

use std::{net::SocketAddr, time::Duration};

mod submission;
pub use submission::{OutcomeUnknown, Passphrase, SubmissionConnection};

use iroh::{
    Endpoint, EndpointAddr, EndpointId, SecretKey,
    endpoint::{
        AuthenticationError, Builder, ConnectError, ConnectWithOptsError, ConnectingError,
        Connection, ConnectionError, RecvStream, SendStream, TransportErrorCode, presets,
    },
};
use peerunlock_core::network::{CONNECT, FrameError, REQUEST, bind, receive, verified_peer_group};
use peerunlock_protocol::{ALPN, DENIED, Message, Status};
use tokio::{sync::watch, time::timeout};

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
    Cancelled,
}

pub fn error_text(error: QueryError) -> &'static str {
    use QueryError::*;
    match error {
        TimedOut => "connection or request timed out",
        Unreachable => "unreachable",
        IdentityVerification => "server identity verification failed",
        KeyExchange => "required peer key exchange X25519MLKEM768 could not be verified",
        ConnectionFailed => "authenticated connection failed",
        Unauthorized => "unauthorized",
        InvalidResponse => "invalid or unsupported protocol response",
        Cancelled => "operation cancelled",
        Interrupted => "exchange interrupted before a valid response",
    }
}

fn endpoint_builder(direct: Option<SocketAddr>) -> Result<Builder, &'static str> {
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
    Ok(builder)
}

pub async fn endpoint(
    key: SecretKey,
    direct: Option<SocketAddr>,
) -> Result<Endpoint, &'static str> {
    bind(endpoint_builder(direct)?, key).await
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
}

// Closing on drop also covers foreign-future cancellation during an exchange.
impl Drop for PeerConnection {
    fn drop(&mut self) {
        self.conn.close(0u32.into(), b"");
    }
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
    if verified_peer_group(&conn).is_none() {
        conn.close(0u32.into(), b"");
        return Err(QueryError::KeyExchange);
    }
    Ok(PeerConnection { conn })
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
    pub status: Status,
    pub path: Option<&'static str>,
}

pub async fn query(ep: &Endpoint, addr: EndpointAddr) -> Result<Observation, QueryError> {
    let conn = connect(ep, addr, CONNECT).await?;
    status(&conn, REQUEST).await.map(|status| Observation {
        server: conn.remote_id(),
        status,
        path: current_path(&conn),
    })
}

/// One transient endpoint. The caller supplies the verified server pin for each dial.
pub struct Client {
    endpoint: Endpoint,
    cancel: watch::Sender<()>,
}

impl Client {
    pub async fn open(
        key: SecretKey,
        direct_only: bool,
        resolver: Option<iroh::dns::DnsResolver>,
    ) -> Result<Self, &'static str> {
        let mut builder = if direct_only {
            Endpoint::builder(presets::Minimal)
        } else {
            Endpoint::builder(presets::N0)
        };
        if let Some(resolver) = resolver {
            builder = builder.dns_resolver(resolver);
        }
        Ok(Self {
            endpoint: bind(builder, key).await?,
            cancel: watch::Sender::new(()),
        })
    }

    pub async fn ping(&self, addr: EndpointAddr) -> Result<(), QueryError> {
        let mut cancel = self.cancel.subscribe();
        tokio::select! {
            biased;
            _ = cancel.changed() => Err(QueryError::Cancelled),
            result = async {
                let conn = connect(&self.endpoint, addr, CONNECT).await?;
                ping(&conn, REQUEST).await
            } => result,
        }
    }

    pub async fn status(&self, addr: EndpointAddr) -> Result<Status, QueryError> {
        let mut cancel = self.cancel.subscribe();
        tokio::select! {
            biased;
            _ = cancel.changed() => Err(QueryError::Cancelled),
            result = query(&self.endpoint, addr) => Ok(result?.status),
        }
    }

    pub async fn unlock(
        &self,
        addr: EndpointAddr,
        id: [u8; 16],
        secret: Passphrase,
    ) -> Result<peerunlock_protocol::UnlockResult, UnlockError> {
        let mut cancel = self.cancel.subscribe();
        unlock(&self.endpoint, addr, id, secret, async {
            let _ = cancel.changed().await;
        })
        .await
    }

    /// Cancel operations already running while keeping the endpoint reusable.
    pub fn cancel_pending(&self) {
        self.cancel.send_replace(());
    }

    pub async fn shutdown(&self) {
        self.cancel_pending();
        self.endpoint.close().await;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnlockError {
    NotSubmitted(QueryError),
    Unconfirmed,
}

/// Before admission a cancellation guarantees no delivery. Once the write
/// future can run, a missing result is ambiguous and the frame is never resent.
pub async fn unlock(
    endpoint: &Endpoint,
    addr: EndpointAddr,
    id: [u8; 16],
    secret: Passphrase,
    cancelled: impl Future<Output = ()>,
) -> Result<peerunlock_protocol::UnlockResult, UnlockError> {
    tokio::pin!(cancelled);
    let submission = tokio::select! {
        biased;
        _ = &mut cancelled => return Err(UnlockError::NotSubmitted(QueryError::Cancelled)),
        result = SubmissionConnection::open(endpoint, addr) => result.map_err(UnlockError::NotSubmitted)?,
    };
    tokio::select! {
        result = submission.submit(id, secret) => result.map_err(|OutcomeUnknown| UnlockError::Unconfirmed),
        _ = cancelled => Err(UnlockError::Unconfirmed),
    }
}
