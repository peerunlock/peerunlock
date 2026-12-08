use super::*;
use crate::{address, endpoint};
use iroh::{
    SecretKey,
    endpoint::{ConnectionError, presets},
};
use peerunlock_core::network::{LOCAL_SUBMISSION, OBSERVATION, bind, receive_request};
use peerunlock_protocol::{ALPN, UnlockRequest};

#[test]
fn production_submission_deadlines() {
    assert_eq!(LOCAL_SUBMISSION, Duration::from_secs(1));
    assert_eq!(OBSERVATION, Duration::from_secs(60));
    assert_eq!(REQUEST, Duration::from_secs(5));
    assert_eq!(RESULT_WAIT, Duration::from_secs(70));
}

#[tokio::test]
async fn inconclusive_submission_response_is_unknown_and_never_retried() {
    let server = bind(
        Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()]),
        SecretKey::generate(),
    )
    .await
    .unwrap();
    let direct = Some(server.bound_sockets()[0]);
    let client = endpoint(SecretKey::generate(), direct).await.unwrap();
    let addr = address(server.id(), direct);
    let id = [7; 16];
    let disposable = [b'x'; 255];
    for (response, fin) in [
        (vec![], true),
        (Message::Pong.frame(), true),
        (vec![0, 0, 0, 3, 0x82, 5, 8], true),
        (vec![0, 0, 0, 3, 0x82, 5, 7, 0], true),
        (vec![0, 0, 0, 3, 0x82, 5], true),
        (vec![0xff; 4], true),
        (
            Message::UnlockResult(UnlockResult::ObservedUnlocked).frame(),
            false,
        ),
    ] {
        let (result, ()) = tokio::join!(
            async {
                let conn = SubmissionConnection::open(&client, addr.clone())
                    .await
                    .unwrap();
                let secret = Passphrase::new(disposable.to_vec().into()).unwrap();
                if fin {
                    conn.submit(id, secret).await
                } else {
                    let wait = Duration::from_millis(300);
                    let start = tokio::time::Instant::now();
                    let result = conn.submit_with_result_wait(id, secret, wait).await;
                    assert!(start.elapsed() >= wait, "incomplete result returned early");
                    result
                }
            },
            async {
                let conn = server.accept().await.unwrap().await.unwrap();
                // Leave credit for a second stream so a retry would be observable.
                conn.set_max_concurrent_bi_streams(2u32.into());
                let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                let payload = receive_request(&mut recv).await.unwrap();
                assert_eq!(payload.bytes().len(), 278);
                let request = UnlockRequest::decode_payload(payload.bytes()).unwrap();
                assert_eq!(request.id, id);
                assert!(request.passphrase() == disposable);
                send.write_all(&response).await.unwrap();
                if fin {
                    send.finish().unwrap();
                }
                // Keep the stream alive until the client ends the exchange. Fail
                // promptly if it waits for the production deadline or retries.
                tokio::select! {
                    closed = timeout(REQUEST, conn.closed()) => assert!(matches!(
                        closed.unwrap(),
                        ConnectionError::ApplicationClosed(close) if close.error_code == 0u32.into()
                    )),
                    Ok(_) = conn.accept_bi() => panic!("unexpected second submission stream"),
                    _ = server.accept() => panic!("unexpected submission connection"),
                }
            }
        );
        assert_eq!(result, Err(OutcomeUnknown));
    }
}
