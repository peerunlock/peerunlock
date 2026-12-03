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
mod tests {
    use super::*;
    use iroh::{
        EndpointAddr,
        endpoint::{ZeroRttStatus, presets},
    };
    use peerunlock_protocol::ALPN;

    #[tokio::test]
    async fn hybrid_group_on_full_and_confirmed_resumed_handshakes() {
        let local = || {
            bind(
                Endpoint::builder(presets::Minimal)
                    .clear_ip_transports()
                    .bind_addr("127.0.0.1:0")
                    .unwrap()
                    .alpns(vec![ALPN.to_vec()]),
                SecretKey::generate(),
            )
        };
        let (client, server) = tokio::join!(local(), local());
        let (client, server) = (client.unwrap(), server.unwrap());
        let groups: Vec<_> = client
            .tls_config()
            .crypto_provider()
            .kx_groups
            .iter()
            .map(|g| g.name())
            .collect();
        assert_eq!(
            groups,
            [
                NamedGroup::X25519MLKEM768,
                NamedGroup::X25519,
                NamedGroup::secp256r1,
                NamedGroup::secp384r1
            ]
        );
        let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
        timeout(CONNECT, async {
            let accept = || async { server.accept().await.unwrap().await.unwrap() };
            let (outgoing, incoming) = tokio::join!(client.connect(addr.clone(), ALPN), accept());
            let outgoing = outgoing.unwrap();
            for conn in [&outgoing, &incoming] {
                assert_eq!(verified_peer_group(conn), Some("X25519MLKEM768"));
            }
            assert_eq!(verified_group(None), None);
            assert_eq!(
                verified_group(Some(Box::new("unexpected metadata type"))),
                None
            );
            for group in [
                None,
                Some(NamedGroup::Unknown(0xffff)),
                Some(NamedGroup::X25519),
                Some(NamedGroup::MLKEM768),
            ] {
                let mut data = outgoing
                    .handshake_data()
                    .unwrap()
                    .downcast::<HandshakeData>()
                    .unwrap();
                data.negotiated_key_exchange_group = group;
                assert_eq!(verified_group(Some(data)), None);
            }
            // Round trip after Finished so the client has received its session ticket.
            incoming.set_max_concurrent_bi_streams(1u32.into());
            let _streams = outgoing.open_bi().await.unwrap();
            outgoing.close(0u32.into(), b"");
            incoming.closed().await;

            let resume = async {
                let connecting = client
                    .connect_with_opts(addr, ALPN, Default::default())
                    .await
                    .unwrap();
                // Test-only witness of PSK acceptance. Never open an early stream.
                let early = connecting.into_0rtt().expect("client has a ticket");
                let ZeroRttStatus::Accepted(conn) = early.handshake_completed().await.unwrap()
                else {
                    panic!("expected accepted resumption");
                };
                conn
            };
            let (outgoing, incoming) = tokio::join!(resume, accept());
            assert_eq!(outgoing.remote_id(), server.id());
            assert_eq!(incoming.remote_id(), client.id());
            for conn in [&outgoing, &incoming] {
                assert_eq!(verified_peer_group(conn), Some("X25519MLKEM768"));
            }
        })
        .await
        .unwrap();
    }
}
