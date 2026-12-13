use super::*;
use iroh::{Endpoint, endpoint::presets};
use peerunlock_core::network::{CONNECT, bind, receive, receive_request};
use peerunlock_protocol::{ALPN, Message, UnlockRequest};
use tokio::time::timeout;

fn disposable(bytes: &[u8]) -> SecretBytes {
    SecretBytes(Zeroizing::new(bytes.to_vec()))
}

#[tokio::test]
async fn raw_identity_and_input_validation() {
    let mut seed = Zeroizing::new([0; 32]);
    generate_private_key(&mut seed[..]).unwrap();
    let first = public_id(&seed[..]).unwrap();
    assert_eq!(first, SecretKey::from_bytes(&seed).public().to_string());
    generate_private_key(&mut seed[..]).unwrap();
    assert_ne!(first, public_id(&seed[..]).unwrap());
    for len in [0, 31, 33] {
        let mut short = Zeroizing::new(vec![0; len]);
        assert!(generate_private_key(&mut short).is_err());
        assert!(public_id(&short).is_err());
        assert!(matches!(
            open_session(disposable(&short), true, vec![]).await,
            Err(ClientError::InvalidPrivateKey)
        ));
    }
    assert!(matches!(
        open_session(disposable(&seed[..]), false, vec!["invalid".into()]).await,
        Err(ClientError::InvalidDns)
    ));
    let session = open_session(disposable(&seed[..]), true, vec![])
        .await
        .unwrap();
    let mut target = Server {
        server_id: first,
        direct_address: None,
    };
    assert!(matches!(
        session.status(target.clone()).await,
        Err(ClientError::InvalidAddress)
    ));
    target.direct_address = Some("invalid".into());
    assert!(matches!(
        session.ping(target.clone()).await,
        Err(ClientError::InvalidAddress)
    ));
    target.direct_address = Some("127.0.0.1:1".into());
    for len in [0, 256] {
        assert!(matches!(
            session
                .unlock(target.clone(), vec![0; 16], disposable(&vec![0; len]))
                .await,
            Err(ClientError::InvalidPassphrase)
        ));
    }
    assert!(matches!(
        session
            .unlock(target.clone(), vec![0; 15], disposable(b"x"))
            .await,
        Err(ClientError::InvalidRequestId)
    ));
    target.server_id = "invalid".into();
    assert!(matches!(
        session.ping(target).await,
        Err(ClientError::InvalidPin)
    ));
    session.shutdown().await.unwrap();
}

async fn server() -> (Endpoint, Server) {
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .alpns(vec![ALPN.to_vec()]);
    let ep = bind(builder, SecretKey::generate()).await.unwrap();
    let target = Server {
        server_id: ep.id().to_string(),
        direct_address: Some(ep.bound_sockets()[0].to_string()),
    };
    (ep, target)
}

#[tokio::test]
async fn session_visits_two_servers_and_submits_exactly_the_observed_request() {
    let (one, first) = server().await;
    let (two, second) = server().await;
    let seed = [42; 32];
    let expected = SecretKey::from_bytes(&seed).public();
    let client = open_session(disposable(&seed), true, vec![]).await.unwrap();
    let id = [9; 16];
    let sample = [0xff, 0, b' '];
    let responder = async {
        for (endpoint, request, reply) in [
            (&one, Message::Ping, Message::Pong),
            (
                &two,
                Message::StatusRequest,
                Message::StatusResponse(Status::Awaiting(id)),
            ),
        ] {
            let conn = endpoint.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), expected);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            assert_eq!(receive(&mut recv).await.unwrap(), request);
            send.write_all(&reply.frame()).await.unwrap();
            send.finish().unwrap();
            conn.closed().await;
        }
        for reply in [Some(UnlockResult::Stale), Some(UnlockResult::Unknown), None] {
            let conn = two.accept().await.unwrap().await.unwrap();
            assert_eq!(conn.remote_id(), expected);
            conn.set_max_concurrent_bi_streams(1u32.into());
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            let payload = receive_request(&mut recv).await.unwrap();
            let request = UnlockRequest::decode_payload(payload.bytes()).unwrap();
            assert_eq!(request.id, id);
            assert!(request.passphrase() == sample);
            if let Some(result) = reply {
                send.write_all(&Message::UnlockResult(result).frame())
                    .await
                    .unwrap();
                send.finish().unwrap();
                conn.closed().await;
            } else {
                conn.close(2u32.into(), b"");
            }
        }
    };
    timeout(CONNECT, async {
        tokio::join!(responder, async {
            client.ping(first).await.unwrap();
            let RequestStatus::Awaiting { request_id } =
                client.status(second.clone()).await.unwrap()
            else {
                panic!("expected awaiting status");
            };
            for outcome in [
                UnlockOutcome::Stale,
                UnlockOutcome::Unknown,
                UnlockOutcome::DeliveryUnconfirmed,
            ] {
                // Each invocation below is an explicit independent API call.
                assert_eq!(
                    client
                        .unlock(second.clone(), request_id.clone(), disposable(&sample))
                        .await
                        .unwrap(),
                    outcome
                );
            }
            client.shutdown().await.unwrap();
            assert!(client.status(second).await.is_err());
        });
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn cancelling_an_unlock_drops_the_connection_while_awaiting_a_reply() {
    let (ep, target) = server().await;
    let client = open_session(disposable(&[7; 32]), true, vec![])
        .await
        .unwrap();
    timeout(CONNECT, async {
        let conn = {
            let unlock = client.unlock(target, vec![0; 16], disposable(b"demo"));
            tokio::pin!(unlock);
            tokio::select! {
                result = &mut unlock => panic!("unexpected early result: {result:?}"),
                conn = async {
                    let conn = ep.accept().await.unwrap().await.unwrap();
                    conn.set_max_concurrent_bi_streams(1u32.into());
                    let (_send, mut recv) = conn.accept_bi().await.unwrap();
                    receive_request(&mut recv).await.unwrap();
                    conn
                } => conn,
            }
        };
        conn.closed().await;
        client.shutdown().await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn explicit_cancellation_distinguishes_admission_from_an_unconfirmed_write() {
    let (ep, target) = server().await;
    let client = open_session(disposable(&[8; 32]), true, vec![])
        .await
        .unwrap();
    timeout(CONNECT, async {
        for admit in [false, true] {
            let (result, ()) = tokio::join!(
                client.unlock(target.clone(), vec![1; 16], disposable(b"demo")),
                async {
                    let conn = ep.accept().await.unwrap().await.unwrap();
                    if admit {
                        conn.set_max_concurrent_bi_streams(1u32.into());
                        let (_send, mut recv) = conn.accept_bi().await.unwrap();
                        receive_request(&mut recv).await.unwrap();
                        client.cancel_pending();
                        conn.closed().await;
                    } else {
                        client.cancel_pending();
                        conn.closed().await;
                    }
                }
            );
            if admit {
                assert_eq!(result.unwrap(), UnlockOutcome::DeliveryUnconfirmed);
            } else {
                assert!(matches!(result, Err(ClientError::Cancelled)));
            }
        }
        client.shutdown().await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn retirement_is_session_local_and_preserves_submission_uncertainty() {
    let (ep, target) = server().await;
    let ordinary = open_session(disposable(&[8; 32]), true, vec![])
        .await
        .unwrap();
    let transaction = open_session(disposable(&[8; 32]), true, vec![])
        .await
        .unwrap();
    timeout(CONNECT, async {
        let late = ordinary.unlock(target.clone(), vec![1; 16], disposable(b"demo"));
        let mut sending =
            Box::pin(transaction.unlock(target.clone(), vec![1; 16], disposable(b"demo")));
        let (conn, _reply) = tokio::select! {
            _ = &mut sending => panic!("expected pending submission"),
            peer = async {
                let conn = ep.accept().await.unwrap().await.unwrap();
                conn.set_max_concurrent_bi_streams(1u32.into());
                let (send, mut recv) = conn.accept_bi().await.unwrap();
                receive_request(&mut recv).await.unwrap();
                (conn, send)
            } => peer,
        };
        ordinary.shutdown().await.unwrap();
        assert!(matches!(late.await, Err(ClientError::Cancelled)));
        tokio::select! {
            biased;
            _ = &mut sending => panic!("ordinary shutdown interrupted submission"),
            _ = std::future::ready(()) => (),
        }
        let (result, shutdown) = tokio::join!(sending, transaction.shutdown());
        assert_eq!(result.unwrap(), UnlockOutcome::DeliveryUnconfirmed);
        shutdown.unwrap();
        conn.closed().await;
        assert!(matches!(
            transaction.status(target).await,
            Err(ClientError::Cancelled)
        ));
    })
    .await
    .unwrap();
}
