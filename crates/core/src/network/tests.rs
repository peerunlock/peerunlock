use super::*;
use iroh::{
    EndpointAddr,
    endpoint::{ZeroRttStatus, presets},
};
use peerunlock_protocol::ALPN;

fn local() -> Builder {
    Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .alpns(vec![ALPN.to_vec()])
}

#[tokio::test]
async fn hybrid_group_on_full_and_confirmed_resumed_handshakes() {
    let server = bind(local(), SecretKey::generate()).await.unwrap();
    check_handshakes(server, NamedGroup::X25519MLKEM768).await;
}

#[tokio::test]
async fn classical_group_rejected_on_full_and_confirmed_resumed_handshakes() {
    let mut provider = aws_lc_rs::default_provider();
    provider.kx_groups = vec![kx_group::X25519];
    let server = configured_endpoint(local(), SecretKey::generate())
        .crypto_provider(provider.into())
        .bind()
        .await
        .unwrap();
    check_handshakes(server, NamedGroup::X25519).await;
}

async fn check_handshakes(server: Endpoint, group: NamedGroup) {
    let client = bind(local(), SecretKey::generate()).await.unwrap();
    let check_group = |conn: &Connection| {
        let data = conn
            .handshake_data()
            .unwrap()
            .downcast::<HandshakeData>()
            .unwrap();
        assert_eq!(data.negotiated_key_exchange_group, Some(group));
        let expected = (group == NamedGroup::X25519MLKEM768).then_some("X25519MLKEM768");
        assert_eq!(verified_peer_group(conn), expected);
    };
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
            check_group(conn);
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
        // Raw test peers grant credit after Finished to witness ticket receipt
        // even in the negative control. No application bytes are sent.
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
            let ZeroRttStatus::Accepted(conn) = early.handshake_completed().await.unwrap() else {
                panic!("expected accepted resumption");
            };
            conn
        };
        let (outgoing, incoming) = tokio::join!(resume, accept());
        assert_eq!(outgoing.remote_id(), server.id());
        assert_eq!(incoming.remote_id(), client.id());
        for conn in [&outgoing, &incoming] {
            check_group(conn);
        }
    })
    .await
    .unwrap();
}
