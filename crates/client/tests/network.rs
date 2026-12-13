use std::time::Duration;

use iroh::{Endpoint, EndpointAddr, SecretKey, endpoint::presets};
use peerunlock_client::{QueryError, connect, ping, status};
use peerunlock_core::network::{CONNECT, REQUEST, bind, receive};
use peerunlock_protocol::{ALPN, Message, Status};
use tokio::time::timeout;

async fn local() -> Endpoint {
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .alpns(vec![ALPN.to_vec()]);
    bind(builder, SecretKey::generate()).await.unwrap()
}

#[tokio::test]
async fn pinned_client_closes_each_exchange_and_keeps_its_identity() {
    let server = local().await;
    let key = SecretKey::generate();
    let expected = key.public();
    let direct = Some(server.bound_sockets()[0]);
    let addr = peerunlock_client::address(server.id(), direct);
    let client = peerunlock_client::Client::open(key, true, None)
        .await
        .unwrap();
    let snapshot = Status::Awaiting([7; 16]);
    let responder = async {
        for (request, reply) in [
            (Message::Ping, Message::Pong),
            (Message::Ping, Message::StatusResponse(snapshot)),
            (Message::StatusRequest, Message::StatusResponse(snapshot)),
        ] {
            let conn = server.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), expected);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            assert_eq!(receive(&mut recv).await.unwrap(), request);
            send.write_all(&reply.frame()).await.unwrap();
            send.finish().unwrap();
            assert!(matches!(conn.closed().await,
                iroh::endpoint::ConnectionError::ApplicationClosed(close)
                    if close.error_code == 0u32.into()));
        }
    };
    timeout(CONNECT, async {
        tokio::join!(responder, async {
            let ping = client.ping(addr.clone());
            drop(client.shutdown()); // An unpolled shutdown has no effect.
            client.cancel_pending(); // A reusable broadcast misses future subscribers.
            ping.await.unwrap();
            assert_eq!(
                client.ping(addr.clone()).await,
                Err(QueryError::InvalidResponse)
            );
            assert_eq!(client.status(addr.clone()).await.unwrap(), snapshot);
        });
        client.shutdown().await.unwrap();
        server.close().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn submission_requires_both_the_pin_and_stream_admission() {
    use peerunlock_client::SubmissionConnection;
    use peerunlock_protocol::DENIED;

    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    timeout(CONNECT, async {
        let (denied, ()) = tokio::join!(SubmissionConnection::open(&client, addr.clone()), async {
            let conn = server.accept().await.unwrap().await.unwrap();
            conn.close(DENIED.into(), b"");
        });
        assert!(matches!(denied, Err(QueryError::Unauthorized)));

        let mut wrong = addr;
        wrong.id = SecretKey::generate().public();
        let (mismatch, _) = tokio::join!(SubmissionConnection::open(&client, wrong), async {
            server.accept().await.unwrap().await
        });
        assert!(matches!(mismatch, Err(QueryError::IdentityVerification)));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn incompatible_alpn_is_a_protocol_error() {
    let (client, server) = tokio::join!(local(), local());
    server.set_alpns(vec![b"unrelated-protocol".to_vec()]);
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    timeout(REQUEST, async {
        let (dial, rejection) = tokio::join!(connect(&client, addr, CONNECT), async {
            server.accept().await.unwrap().await
        });
        assert!(rejection.is_err());
        assert_eq!(dial.unwrap_err(), QueryError::InvalidResponse);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn bounded_connect_and_ping_waits() {
    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    // Hold the handshake in the accept queue, then let it proceed on a fresh connection.
    let short = Duration::from_millis(100);
    assert_eq!(
        connect(&client, addr, short).await.unwrap_err(),
        QueryError::TimedOut
    );
    let (client, server) = tokio::join!(local(), local());
    let (conn, incoming) = tokio::join!(
        connect(
            &client,
            EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]),
            CONNECT
        ),
        async {
            timeout(CONNECT, async {
                server.accept().await.unwrap().await.unwrap()
            })
            .await
            .unwrap()
        }
    );
    let conn = conn.unwrap();
    assert!(timeout(short, conn.open_bi()).await.is_err());
    incoming.set_max_concurrent_bi_streams(1u32.into());
    assert_eq!(ping(&conn, short).await, Err(QueryError::TimedOut));
    drop(incoming);
}

#[tokio::test]
async fn status_requires_a_complete_supported_response_and_fin() {
    let (client, server) = tokio::join!(local(), local());
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    use QueryError::{Interrupted, InvalidResponse, TimedOut};
    enum End {
        Fin,
        Hold,
        Disconnect,
    }
    use End::*;
    let frames = [
        (vec![], Disconnect, Interrupted),
        (vec![0xff; 4], Hold, InvalidResponse),
        (vec![0, 0, 0, 0], Fin, InvalidResponse),
        (vec![0, 0, 0], Fin, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3], Fin, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3, 0xff], Fin, InvalidResponse),
        (vec![0, 0, 0, 3, 0x82, 3, 1, 0], Fin, InvalidResponse),
        (Message::Pong.frame(), Fin, InvalidResponse),
        (
            Message::StatusResponse(Status::NotAwaiting).frame(),
            Hold,
            TimedOut,
        ),
    ];
    for (frame, end, expected_error) in frames {
        let (conn, incoming) = tokio::join!(connect(&client, addr.clone(), CONNECT), async {
            server.accept().await.unwrap().await.unwrap()
        },);
        let conn = conn.unwrap();
        incoming.set_max_concurrent_bi_streams(1u32.into());
        let (_, result) = tokio::join!(
            async {
                let (mut send, mut recv) = incoming.accept_bi().await.unwrap();
                assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
                send.write_all(&frame).await.unwrap();
                match end {
                    Fin => send.finish().unwrap(),
                    Hold => (),
                    Disconnect => incoming.close(0u32.into(), b""),
                }
                incoming.closed().await;
            },
            async {
                let limit = match end {
                    Hold => Duration::from_millis(300),
                    Fin | Disconnect => REQUEST,
                };
                let result = status(&conn, limit).await;
                conn.close(0u32.into(), b"");
                result
            }
        );
        assert_eq!(result, Err(expected_error));
    }
}

#[tokio::test]
async fn retirement_joins_active_calls_and_rejects_late_first_polls() {
    use peerunlock_client::{Client, Passphrase, UnlockError};
    use std::task::{Context, Waker};
    use zeroize::Zeroizing;

    let server = local().await;
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    let client = Client::open(SecretKey::generate(), true, None)
        .await
        .unwrap();
    let late = client.status(addr.clone());
    let mut active = Box::pin(client.status(addr.clone()));
    let mut ping = Box::pin(client.ping(addr.clone()));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(active.as_mut().poll(&mut cx).is_pending());
    assert!(ping.as_mut().poll(&mut cx).is_pending());

    for _ in 0..3 {
        let mut waiter = Box::pin(client.shutdown());
        assert!(waiter.as_mut().poll(&mut cx).is_pending());
    }
    assert_eq!(late.await, Err(QueryError::Cancelled));
    let secret = Passphrase::new(Zeroizing::new(vec![1])).unwrap();
    assert_eq!(
        client.unlock(addr.clone(), [1; 16], secret).await,
        Err(UnlockError::NotSubmitted(QueryError::Cancelled))
    );
    assert_eq!(active.await, Err(QueryError::Cancelled));
    drop(ping);
    timeout(CONNECT, async {
        tokio::try_join!(client.shutdown(), client.shutdown()).unwrap();
        client.shutdown().await.unwrap();
        assert_eq!(client.ping(addr).await, Err(QueryError::Cancelled));
        server.close().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropping_one_status_preserves_a_sibling_and_replacement() {
    let server = local().await;
    let addr = EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0]);
    let key = SecretKey::generate();
    timeout(CONNECT, async {
        for _ in 0..3 {
            let client = peerunlock_client::Client::open(key.clone(), true, None)
                .await
                .unwrap();
            let accept = async || {
                let conn = server.accept().await.unwrap().await.unwrap();
                conn.set_max_concurrent_bi_streams(1u32.into());
                let (send, mut recv) = conn.accept_bi().await.unwrap();
                assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
                (conn, send)
            };
            let mut first = Box::pin(client.status(addr.clone()));
            let (one, _held) = tokio::select! {
                _ = &mut first => panic!("expected pending status"),
                pair = accept() => pair,
            };
            let mut second = Box::pin(client.status(addr.clone()));
            let (two, mut send) = tokio::select! {
                _ = &mut second => panic!("expected pending sibling"),
                pair = accept() => pair,
            };
            drop(first);
            one.closed().await;
            send.write_all(&Message::StatusResponse(Status::NotAwaiting).frame())
                .await
                .unwrap();
            send.finish().unwrap();
            assert_eq!(second.await, Ok(Status::NotAwaiting));
            two.closed().await;
            client.shutdown().await.unwrap();
            assert_eq!(
                client.status(addr.clone()).await,
                Err(QueryError::Cancelled)
            );
        }
        server.close().await;
    })
    .await
    .unwrap();
}
