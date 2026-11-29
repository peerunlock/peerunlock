//! Shared Iroh endpoint configuration and bounded stream framing.

use std::time::Duration;

use iroh::{
    Endpoint, SecretKey,
    endpoint::{Builder, QuicTransportConfig, ReadExactError, RecvStream},
};
use peerunlock_protocol::{MAX_PAYLOAD, Message};
use tokio::time::timeout;

pub const CONNECT: Duration = Duration::from_secs(20);
pub const REQUEST: Duration = Duration::from_secs(5);

/// Bind with the shared transport limits. The caller selects discovery and listening ALPNs.
pub async fn bind(builder: Builder, key: SecretKey) -> Result<Endpoint, &'static str> {
    let config = QuicTransportConfig::builder()
        // No application stream credit during the handshake, including resumed sessions.
        .max_concurrent_bidi_streams(0u32.into())
        .max_concurrent_uni_streams(0u32.into())
        .stream_receive_window(1024u32.into())
        .receive_window(1024u32.into())
        .datagram_receive_buffer_size(None)
        .build();
    timeout(
        CONNECT,
        builder.secret_key(key).transport_config(config).bind(),
    )
    .await
    .map_err(|_| "endpoint setup timed out; check local networking")?
    .map_err(|_| "cannot bind endpoint; check local network configuration")
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    Invalid,
    Interrupted,
}

impl From<ReadExactError> for FrameError {
    fn from(error: ReadExactError) -> Self {
        match error {
            ReadExactError::FinishedEarly(_) => Self::Invalid,
            ReadExactError::ReadError(_) => Self::Interrupted,
        }
    }
}

pub async fn receive(recv: &mut RecvStream) -> Result<Message, FrameError> {
    let mut header = [0; 4];
    recv.read_exact(&mut header).await?;
    let length = u32::from_be_bytes(header) as usize;
    let mut buffer = [0; MAX_PAYLOAD];
    let payload = buffer.get_mut(..length).ok_or(FrameError::Invalid)?;
    if payload.is_empty() {
        return Err(FrameError::Invalid);
    }
    recv.read_exact(payload).await?;
    let message = Message::decode_payload(payload).ok_or(FrameError::Invalid)?;
    if recv
        .read(&mut [0])
        .await
        .map_err(|_| FrameError::Interrupted)?
        .is_some()
    {
        return Err(FrameError::Invalid);
    }
    Ok(message)
}
