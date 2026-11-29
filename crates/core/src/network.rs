//! Shared Iroh endpoint configuration and bounded stream framing.

use std::time::Duration;

use iroh::{
    Endpoint, SecretKey,
    endpoint::{Builder, QuicTransportConfig, RecvStream},
};
use peerunlock_protocol::{FRAME_SIZE, LENGTH_PREFIX, Message};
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

pub async fn expect(recv: &mut RecvStream, expected: Message) -> Result<(), &'static str> {
    let mut frame = [0; FRAME_SIZE];
    let (prefix, body) = frame.split_at_mut(LENGTH_PREFIX.len());
    recv.read_exact(prefix)
        .await
        .map_err(|_| "missing or incomplete frame header")?;
    if prefix != LENGTH_PREFIX {
        return Err("invalid frame length");
    }
    recv.read_exact(body)
        .await
        .map_err(|_| "incomplete frame")?;
    if Message::decode(&frame) != Some(expected) {
        return Err("unexpected or malformed message");
    }
    if recv
        .read(&mut [0])
        .await
        .map_err(|_| "stream reset")?
        .is_some()
    {
        return Err("trailing data after frame");
    }
    Ok(())
}
