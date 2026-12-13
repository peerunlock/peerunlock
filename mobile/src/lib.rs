//! Internal bindings for official clients. The caller owns identity and enrollment storage.
use std::sync::Arc;

use iroh::{
    EndpointAddr, SecretKey,
    dns::{DnsResolver, NameserverConfig},
};
use peerunlock_client::{Client, Passphrase, QueryError, UnlockError, address, error_text};
use peerunlock_protocol::{Status, UnlockResult};
use zeroize::Zeroizing;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum ClientError {
    #[error("expected exactly 32 private seed bytes")]
    InvalidPrivateKey,
    #[error("invalid server public ID")]
    InvalidPin,
    #[error("direct-only sessions require a numeric IP address and port")]
    InvalidAddress,
    #[error("discovery sessions must omit the direct address")]
    UnexpectedAddress,
    #[error("invalid DNS server IP address")]
    InvalidDns,
    #[error("expected exactly 16 request ID bytes")]
    InvalidRequestId,
    #[error("passphrase must contain 1 to 255 bytes")]
    InvalidPassphrase,
    #[error("{reason}")]
    Endpoint { reason: String },
    #[error("{}", error_text(QueryError::TimedOut))]
    TimedOut,
    #[error("{}", error_text(QueryError::Unreachable))]
    Unreachable,
    #[error("{}", error_text(QueryError::IdentityVerification))]
    IdentityVerification,
    #[error("{}", error_text(QueryError::KeyExchange))]
    KeyExchange,
    #[error("{}", error_text(QueryError::ConnectionFailed))]
    ConnectionFailed,
    #[error("{}", error_text(QueryError::Unauthorized))]
    Unauthorized,
    #[error("{}", error_text(QueryError::InvalidResponse))]
    InvalidResponse,
    #[error("{}", error_text(QueryError::Interrupted))]
    Interrupted,
    #[error("{}", error_text(QueryError::Cancelled))]
    Cancelled,
    #[error("client retired but cleanup could not be confirmed")]
    ShutdownFailed,
}

impl From<QueryError> for ClientError {
    fn from(error: QueryError) -> Self {
        match error {
            QueryError::TimedOut => Self::TimedOut,
            QueryError::Unreachable => Self::Unreachable,
            QueryError::IdentityVerification => Self::IdentityVerification,
            QueryError::KeyExchange => Self::KeyExchange,
            QueryError::ConnectionFailed => Self::ConnectionFailed,
            QueryError::Unauthorized => Self::Unauthorized,
            QueryError::InvalidResponse => Self::InvalidResponse,
            QueryError::Interrupted => Self::Interrupted,
            QueryError::Cancelled => Self::Cancelled,
        }
    }
}

// Own the lifted async argument immediately, even if Kotlin cancels before
// the first poll. The Kotlin representation is a ByteArray.
pub struct SecretBytes(Zeroizing<Vec<u8>>);

uniffi::custom_type!(SecretBytes, Vec<u8>, {
    try_lift: |bytes| Ok(SecretBytes(Zeroizing::new(bytes))),
    lower: |secret| { let mut bytes = secret.0; std::mem::take(&mut *bytes) },
});

fn signing_key(seed: &[u8]) -> Result<SecretKey, ClientError> {
    Ok(SecretKey::from_bytes(
        seed.try_into()
            .map_err(|_| ClientError::InvalidPrivateKey)?,
    ))
}

/// Fill the caller's writable direct buffer (exactly 32 remaining bytes).
#[uniffi::export]
pub fn generate_private_key(output: &mut [u8]) -> Result<(), ClientError> {
    let output: &mut [u8; 32] = output
        .try_into()
        .map_err(|_| ClientError::InvalidPrivateKey)?;
    let seed = Zeroizing::new(SecretKey::generate().to_bytes());
    output.copy_from_slice(&*seed);
    Ok(())
}

#[uniffi::export]
pub fn public_id(private_key: &[u8]) -> Result<String, ClientError> {
    Ok(signing_key(private_key)?.public().to_string())
}

#[derive(uniffi::Enum, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    Unavailable,
    NotAwaiting,
    Awaiting { request_id: Vec<u8> },
}

#[derive(uniffi::Enum, Debug, PartialEq, Eq)]
pub enum UnlockOutcome {
    ObservedUnlocked,
    NewRequest,
    Stale,
    NoPending,
    Busy,
    Unavailable,
    UnsupportedPassphrase,
    Unknown,
    DeliveryUnconfirmed,
}

#[derive(uniffi::Record, Clone)]
pub struct Server {
    pub server_id: String,
    pub direct_address: Option<String>,
}

#[derive(uniffi::Object)]
pub struct ClientSession {
    client: Client,
    direct_only: bool,
}

impl ClientSession {
    fn target(&self, server: Server) -> Result<EndpointAddr, ClientError> {
        let id = server
            .server_id
            .parse()
            .map_err(|_| ClientError::InvalidPin)?;
        let route = match (self.direct_only, server.direct_address) {
            (false, None) => None,
            (false, Some(_)) => return Err(ClientError::UnexpectedAddress),
            (true, None) => return Err(ClientError::InvalidAddress),
            (true, Some(addr)) => Some(addr.parse().map_err(|_| ClientError::InvalidAddress)?),
        };
        Ok(address(id, route))
    }
}

#[uniffi::export(async_runtime = "tokio")]
pub async fn open_session(
    private_key: SecretBytes,
    direct_only: bool,
    dns_servers: Vec<String>,
) -> Result<Arc<ClientSession>, ClientError> {
    let key = signing_key(&private_key.0)?;
    drop(private_key);
    // The app supplies the active LinkProperties DNS snapshot. The explicit
    // resolver avoids depending on an Android JVM/context pointer.
    let mut dns = DnsResolver::builder();
    for addr in dns_servers {
        let ip = addr.parse().map_err(|_| ClientError::InvalidDns)?;
        dns = dns.add_nameserver_config(NameserverConfig::udp(ip));
    }
    let client = Client::open(key, direct_only, Some(dns.build()))
        .await
        .map_err(|reason| ClientError::Endpoint {
            reason: reason.into(),
        })?;
    Ok(Arc::new(ClientSession {
        client,
        direct_only,
    }))
}

#[uniffi::export(async_runtime = "tokio")]
impl ClientSession {
    pub async fn ping(&self, server: Server) -> Result<(), ClientError> {
        Ok(self.client.ping(self.target(server)?).await?)
    }

    pub async fn status(&self, server: Server) -> Result<RequestStatus, ClientError> {
        Ok(match self.client.status(self.target(server)?).await? {
            Status::Unavailable => RequestStatus::Unavailable,
            Status::NotAwaiting => RequestStatus::NotAwaiting,
            Status::Awaiting(id) => RequestStatus::Awaiting {
                request_id: id.to_vec(),
            },
        })
    }

    pub async fn unlock(
        &self,
        server: Server,
        request_id: Vec<u8>,
        passphrase: SecretBytes,
    ) -> Result<UnlockOutcome, ClientError> {
        let addr = self.target(server)?;
        let id = request_id
            .try_into()
            .map_err(|_| ClientError::InvalidRequestId)?;
        let secret = Passphrase::new(passphrase.0).map_err(|_| ClientError::InvalidPassphrase)?;
        Ok(match self.client.unlock(addr, id, secret).await {
            Err(UnlockError::NotSubmitted(reason)) => return Err(reason.into()),
            Err(UnlockError::Unconfirmed) => UnlockOutcome::DeliveryUnconfirmed,
            Ok(UnlockResult::ObservedUnlocked) => UnlockOutcome::ObservedUnlocked,
            Ok(UnlockResult::NewRequest) => UnlockOutcome::NewRequest,
            Ok(UnlockResult::Stale) => UnlockOutcome::Stale,
            Ok(UnlockResult::NoPending) => UnlockOutcome::NoPending,
            Ok(UnlockResult::Busy) => UnlockOutcome::Busy,
            Ok(UnlockResult::Unavailable) => UnlockOutcome::Unavailable,
            Ok(UnlockResult::UnsupportedPassphrase) => UnlockOutcome::UnsupportedPassphrase,
            Ok(UnlockResult::Unknown) => UnlockOutcome::Unknown,
        })
    }

    pub fn cancel_pending(&self) {
        self.client.cancel_pending();
    }

    pub async fn shutdown(&self) -> Result<(), ClientError> {
        self.client
            .shutdown()
            .await
            .map_err(|_| ClientError::ShutdownFailed)
    }
}

#[cfg(test)]
mod tests;
