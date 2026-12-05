//! Shared Iroh endpoint configuration and bounded stream framing.

use std::{any::Any, time::Duration};

use iroh::{
    Endpoint, SecretKey,
    endpoint::{Builder, Connection, QuicTransportConfig, ReadExactError, RecvStream},
};
use noq::{
    crypto::rustls::HandshakeData,
    rustls::{
        NamedGroup,
        crypto::aws_lc_rs::{self, kx_group},
    },
};
use peerunlock_protocol::{MAX_PUBLIC_PAYLOAD, Message, UNLOCK_PAYLOAD_LEN};
use tokio::time::timeout;
use zeroize::Zeroizing;

pub const CONNECT: Duration = Duration::from_secs(20);
pub const LOCAL_SUBMISSION: Duration = Duration::from_secs(1);
pub const OBSERVATION: Duration = Duration::from_secs(60);
pub const RESULT_WAIT: Duration = Duration::from_secs(70);
pub const REQUEST: Duration = Duration::from_secs(5);

/// Apply the shared transport limits before binding either endpoint.
pub fn configured_endpoint(builder: Builder, key: SecretKey) -> Builder {
    // This provider also serves relay and discovery TLS. Enforce the peer
    // requirement on the completed connection, not on this shared offer.
    let mut provider = aws_lc_rs::default_provider();
    provider.kx_groups = vec![
        kx_group::X25519MLKEM768,
        kx_group::X25519,
        kx_group::SECP256R1,
        kx_group::SECP384R1,
    ];
    let config = QuicTransportConfig::builder()
        // No application stream credit during the handshake, including resumed sessions.
        .max_concurrent_bidi_streams(0u32.into())
        .max_concurrent_uni_streams(0u32.into())
        .stream_receive_window(1024u32.into())
        .receive_window(1024u32.into())
        .datagram_receive_buffer_size(None)
        .build();
    builder
        .crypto_provider(provider.into())
        .min_relay_protocol_version(iroh::RelayProtocolVersion::V3)
        .secret_key(key)
        .transport_config(config)
}

/// Only accepts Iroh's handshake-completed connection type, on either side.
pub fn verified_peer_group(conn: &Connection) -> Option<&'static str> {
    verified_group(conn.handshake_data())
}

fn verified_group(data: Option<Box<dyn Any>>) -> Option<&'static str> {
    let group = data?
        .downcast::<HandshakeData>()
        .ok()?
        .negotiated_key_exchange_group?;
    if group == NamedGroup::X25519MLKEM768 {
        group.as_str()
    } else {
        None
    }
}

pub async fn bind(builder: Builder, key: SecretKey) -> Result<Endpoint, &'static str> {
    timeout(CONNECT, configured_endpoint(builder, key).bind())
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
    let frame = receive_payload(recv, &[1, 3, MAX_PUBLIC_PAYLOAD]).await?;
    Message::decode_payload(frame.bytes()).ok_or(FrameError::Invalid)
}

// This owner deliberately exposes neither Debug nor Clone. Also covers malformed
// frames and cancellation between a partial read and FIN.
/// ```compile_fail
/// use peerunlock_core::network::Payload;
/// fn log(frame: &Payload) { eprintln!("{frame:?}"); }
/// ```
pub struct Payload(Zeroizing<Vec<u8>>);

impl Payload {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

pub async fn receive_request(recv: &mut RecvStream) -> Result<Payload, FrameError> {
    receive_payload(recv, &[1, UNLOCK_PAYLOAD_LEN]).await
}

async fn receive_payload(
    recv: &mut RecvStream,
    allowed_lengths: &[usize],
) -> Result<Payload, FrameError> {
    let mut header = Zeroizing::new([0; 4]);
    recv.read_exact(&mut header[..]).await?;
    let length = u32::from_be_bytes(*header) as usize;
    if !allowed_lengths.contains(&length) {
        return Err(FrameError::Invalid);
    }
    let mut payload = Payload(Zeroizing::new(vec![0; length]));
    recv.read_exact(&mut payload.0).await?;
    if recv
        .read(&mut header[..1])
        .await
        .map_err(|_| FrameError::Interrupted)?
        .is_some()
    {
        return Err(FrameError::Invalid);
    }
    Ok(payload)
}

#[cfg(test)]
mod tests;
