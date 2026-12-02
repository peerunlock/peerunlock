//! Real QUIC endpoints on loopback. No relay or address lookup services.
use super::*;
use crate::backend::Simulation;
use iroh::{
    EndpointAddr, SecretKey,
    endpoint::{ConnectError, ConnectingError, ConnectionError, TransportErrorCode, presets},
};
use peerunlock::network::{QueryError, connect, ping, status};
use peerunlock_core::network::{bind, receive};
use peerunlock_protocol::{ALPN, Status};
use std::time::Duration;
use tokio::sync::oneshot;

async fn local(server: bool) -> Endpoint {
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap();
    let builder = if server {
        builder.alpns(vec![ALPN.to_vec()])
    } else {
        builder
    };
    bind(builder, SecretKey::generate()).await.unwrap()
}

fn address(server: &Endpoint) -> EndpointAddr {
    EndpointAddr::new(server.id()).with_ip_addr(server.bound_sockets()[0])
}

fn start(
    server: &Endpoint,
    peers: &[EndpointId],
) -> (oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    start_with_backend(server, peers, Backend::Unconfigured)
}

fn start_with_backend(
    server: &Endpoint,
    peers: &[EndpointId],
    backend: Backend,
) -> (oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    let (stop, stopped) = oneshot::channel();
    let ep = server.clone();
    let allowed = peers.iter().copied().collect();
    let task = tokio::spawn(async move {
        serve(&ep, allowed, backend, async { stopped.await.unwrap() })
            .await
            .unwrap();
        ep.close().await;
    });
    (stop, task)
}

async fn exchange(client: &Endpoint, server: &Endpoint) {
    let conn = connect(client, address(server), CONNECT).await.unwrap();
    assert_eq!(conn.remote_id(), server.id());
    ping(&conn, REQUEST).await.unwrap();
    conn.close(0u32.into(), b"");
}

#[tokio::test]
async fn authorized_concurrent_repeated_and_shutdown_with_pending_request() {
    let (a, b, server) = tokio::join!(local(false), local(false), local(true));
    let (stop, task) = start(&server, &[a.id(), b.id()]);
    for _ in 0..2 {
        tokio::join!(exchange(&a, &server), exchange(&b, &server));
    }
    let pending = connect(&a, address(&server), CONNECT).await.unwrap();
    stop.send(()).unwrap();
    timeout(REQUEST, task).await.unwrap().unwrap();
    timeout(REQUEST, pending.closed()).await.unwrap();
}

#[tokio::test]
async fn unauthorized_peer_and_wrong_request_receive_no_pong() {
    let (client, other, server) = tokio::join!(local(false), local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let denied = connect(&other, address(&server), CONNECT).await.unwrap();
    assert!(ping(&denied, REQUEST).await.is_err());
    assert!(
        matches!(denied.closed().await, iroh::endpoint::ConnectionError::ApplicationClosed(reason) if reason.error_code == 1u32.into() && reason.reason.is_empty())
    );

    for invalid in [
        Message::Pong.frame(),
        Message::StatusResponse(Status::Unavailable).frame(),
        vec![0, 0, 0, 1, 2, 0],
        vec![0xff; 4],
        vec![0, 0, 0, 1],
        vec![0, 0, 0, 1, 0, 0],
    ] {
        let conn = connect(&client, address(&server), CONNECT).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        send.write_all(&invalid).await.unwrap();
        send.finish().unwrap();
        assert!(timeout(REQUEST, receive(&mut recv)).await.unwrap().is_err());
    }
    assert_eq!(observe(&client, &server).await, Ok(Status::Unavailable));
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn correct_address_cannot_replace_expected_identity() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let mut wrong = address(&server);
    wrong.id = SecretKey::generate().public();
    assert!(
        connect(&client, wrong, Duration::from_secs(2))
            .await
            .is_err()
    );
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn unsupported_alpn_is_rejected_during_handshake() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let error = timeout(
        REQUEST,
        client.connect(address(&server), b"unrelated-protocol"),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(matches!(error, ConnectError::Connecting {
        source: ConnectingError::ConnectionError {
            source: ConnectionError::ConnectionClosed(close), ..
        }, ..
    } if close.error_code == TransportErrorCode::crypto(120)));
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn incomplete_request_expires_without_pong() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    let conn = connect(&client, address(&server), CONNECT).await.unwrap();
    let (mut send, mut recv) = conn.open_bi().await.unwrap();
    send.write_all(&Message::Ping.frame()).await.unwrap();
    // Hold FIN. A complete payload alone must never elicit a response.
    let read = timeout(REQUEST + Duration::from_secs(2), recv.read(&mut [0]))
        .await
        .unwrap();
    assert!(!matches!(read, Ok(Some(_))));
    exchange(&client, &server).await;
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn full_worker_pool_refuses_connections_then_recovers() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    // Each authorized Ping has received a Pong, but its worker is still waiting
    // for the client to close. Start them together within the exchange deadline.
    let mut dials = JoinSet::new();
    for _ in 0..CONNECTIONS {
        let client = client.clone();
        let addr = address(&server);
        dials.spawn(async move {
            let conn = connect(&client, addr, CONNECT).await.unwrap();
            ping(&conn, REQUEST).await.unwrap();
            conn
        });
    }
    let held = dials.join_all().await;
    let error = timeout(REQUEST, client.connect(address(&server), ALPN))
        .await
        .unwrap()
        .unwrap_err();
    let ConnectError::Connecting {
        source:
            ConnectingError::ConnectionError {
                source: ConnectionError::ConnectionClosed(close),
                ..
            },
        ..
    } = error
    else {
        panic!("expected QUIC connection refusal, got {error}")
    };
    assert_eq!(close.error_code, TransportErrorCode::CONNECTION_REFUSED);
    assert!(held.iter().all(|conn| conn.close_reason().is_none()));

    for conn in held {
        conn.close(0u32.into(), b"");
    }
    // Close notifications and completed workers are reaped asynchronously.
    timeout(CONNECT, async {
        loop {
            if let Ok(conn) = connect(&client, address(&server), REQUEST).await {
                ping(&conn, REQUEST).await.unwrap();
                conn.close(0u32.into(), b"");
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    stop.send(()).unwrap();
    task.await.unwrap();
}

async fn observe(client: &Endpoint, server: &Endpoint) -> Result<Status, QueryError> {
    let conn = connect(client, address(server), CONNECT).await?;
    let observation = status(&conn, REQUEST).await;
    conn.close(0u32.into(), b"");
    observation
}

#[tokio::test]
async fn status_follows_local_lifetime_for_authorized_clients_only() {
    let (a, b, other, server) = tokio::join!(local(false), local(false), local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([7; 8])));
    let (stop, task) = start_with_backend(
        &server,
        &[a.id(), b.id()],
        Backend::Simulated(source.clone()),
    );
    assert_eq!(observe(&a, &server).await, Ok(Status::NotAwaiting));
    source.lock().unwrap().replace();
    let (first, repeated, denied) = tokio::join!(
        observe(&a, &server),
        observe(&b, &server),
        observe(&other, &server)
    );
    let Ok(Status::Awaiting(first_id)) = first else {
        panic!("expected pending request")
    };
    assert_eq!(first, repeated);
    assert_eq!(denied, Err(QueryError::Unauthorized));
    source.lock().unwrap().replace();
    let Ok(Status::Awaiting(second_id)) = observe(&a, &server).await else {
        panic!("expected replacement")
    };
    assert_ne!(second_id, first_id);
    source.lock().unwrap().withdraw();
    assert_eq!(observe(&b, &server).await, Ok(Status::NotAwaiting));
    source.lock().unwrap().replace();
    source.lock().unwrap().fail();
    assert_eq!(observe(&a, &server).await, Ok(Status::Unavailable));
    source.lock().unwrap().replace();
    let Ok(Status::Awaiting(recovered)) = observe(&a, &server).await else {
        panic!("expected fresh request after recovery")
    };
    assert_ne!(recovered, second_id);
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn batch_reaches_independent_daemons_despite_unreachable_pin() {
    use iroh::address_lookup::memory::MemoryLookup;
    use std::collections::BTreeMap;

    let (one, two) = tokio::join!(local(true), local(true));
    let lookup = MemoryLookup::new();
    lookup.add_endpoint_info(address(&one));
    lookup.add_endpoint_info(address(&two));
    let builder = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .address_lookup(lookup);
    let client = bind(builder, SecretKey::generate()).await.unwrap();
    let (stop_one, first) = start(&one, &[client.id()]);
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([9; 8])));
    let (stop_two, second) = start_with_backend(&two, &[client.id()], Backend::Simulated(source));
    let mut targets = BTreeMap::from([("absent".into(), SecretKey::generate().public())]);
    // More aliases than worker slots exercises refilling the batch.
    for i in 0..6 {
        targets.insert(
            format!("host-{i}"),
            if i % 2 == 0 { one.id() } else { two.id() },
        );
    }
    let results = peerunlock::network::statuses(&client, targets, None)
        .await
        .unwrap();
    assert_eq!(results.len(), 7);
    assert!(matches!(
        results["absent"],
        Err(QueryError::Unreachable | QueryError::TimedOut)
    ));
    for i in 0..6 {
        let observation = results[&format!("host-{i}")].as_ref().unwrap();
        assert_eq!(
            observation.status,
            if i % 2 == 0 {
                Status::Unavailable
            } else {
                Status::NotAwaiting
            }
        );
    }
    stop_one.send(()).unwrap();
    stop_two.send(()).unwrap();
    first.await.unwrap();
    second.await.unwrap();
}

use crate::backend::DISPOSABLE;
use peerunlock::{network::SubmissionConnection, secret::Passphrase};

async fn submit(client: &Endpoint, server: &Endpoint, id: [u8; 16], bytes: &[u8]) -> UnlockResult {
    let submission = SubmissionConnection::open(client, address(server))
        .await
        .unwrap();
    submission
        .submit(id, Passphrase::new(bytes.to_vec().into()).unwrap())
        .await
        .unwrap()
}

async fn pending(client: &Endpoint, server: &Endpoint) -> [u8; 16] {
    let Status::Awaiting(id) = observe(client, server).await.unwrap() else {
        panic!("fixture has no pending request");
    };
    id
}

async fn wait_for_acceptance(source: &std::sync::Mutex<Simulation>, count: usize) {
    timeout(REQUEST, async {
        while source.lock().unwrap().accepted < count {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn one_use_ids_competing_clients_and_verified_results() {
    use UnlockResult::*;
    let (a, b, server) = tokio::join!(local(false), local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([1; 8])));
    let (stop, task) = start_with_backend(
        &server,
        &[a.id(), b.id()],
        Backend::Simulated(source.clone()),
    );
    assert_eq!(submit(&a, &server, [0; 16], DISPOSABLE).await, NoPending);
    source.lock().unwrap().replace();
    let old = pending(&a, &server).await;
    source.lock().unwrap().replace();
    assert_eq!(submit(&a, &server, old, DISPOSABLE).await, Stale);
    let id = pending(&a, &server).await;
    source.lock().unwrap().withdraw();
    assert_eq!(submit(&a, &server, id, DISPOSABLE).await, NoPending);
    source.lock().unwrap().replace();
    let id = pending(&a, &server).await;
    assert_eq!(
        submit(&a, &server, id, b"incorrect fixture").await,
        NewRequest
    );
    assert_eq!(submit(&b, &server, id, DISPOSABLE).await, Stale);
    let id = pending(&a, &server).await;
    assert_eq!(id, pending(&b, &server).await);
    let (release, gate) = oneshot::channel();
    source.lock().unwrap().release = Some(gate);
    let left = submit(&a, &server, id, DISPOSABLE);
    let right = submit(&b, &server, id, DISPOSABLE);
    tokio::pin!(left, right);
    let (rejected, observing) = tokio::select! {
        result = &mut left => (result, right),
        result = &mut right => (result, left),
    };
    assert_eq!(rejected, NoPending);
    assert_eq!(observe(&b, &server).await, Ok(Status::NotAwaiting));
    exchange(&b, &server).await;
    source.lock().unwrap().replace();
    let next = pending(&b, &server).await;
    assert_ne!(id, next);
    assert_eq!(submit(&b, &server, id, DISPOSABLE).await, Stale);
    assert_eq!(submit(&b, &server, next, DISPOSABLE).await, Busy);
    assert_eq!(source.lock().unwrap().accepted, 2);
    release.send(()).unwrap();
    assert_eq!(observing.await, NewRequest);
    let next = pending(&b, &server).await;
    assert_eq!(
        submit(&b, &server, next, DISPOSABLE).await,
        ObservedUnlocked
    );
    assert_eq!(submit(&a, &server, next, DISPOSABLE).await, NoPending);
    assert_eq!(source.lock().unwrap().accepted, 3);
    for failure in [Unavailable, Unknown] {
        source.lock().unwrap().replace();
        let id = pending(&a, &server).await;
        source.lock().unwrap().next_result = Some(failure);
        assert_eq!(submit(&a, &server, id, DISPOSABLE).await, failure);
        assert_eq!(observe(&a, &server).await, Ok(Status::Unavailable));
    }
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn disconnect_keeps_observation_until_timeout_and_releases_the_next_publication() {
    let (client, server) = tokio::join!(local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([3; 8])));
    let (stop, task) =
        start_with_backend(&server, &[client.id()], Backend::Simulated(source.clone()));
    source.lock().unwrap().replace();
    let id = pending(&client, &server).await;
    let (mut release, gate) = oneshot::channel();
    source.lock().unwrap().release = Some(gate);
    let conn = connect(&client, address(&server), CONNECT).await.unwrap();
    let (mut send, _recv) = conn.open_bi().await.unwrap();
    send.write_all(UnlockRequest::new(id, DISPOSABLE).unwrap().frame().bytes())
        .await
        .unwrap();
    send.finish().unwrap();
    wait_for_acceptance(&source, 1).await;
    conn.close(0u32.into(), b"");
    source.lock().unwrap().replace();
    let next = pending(&client, &server).await;
    assert_eq!(
        submit(&client, &server, next, DISPOSABLE).await,
        UnlockResult::Busy
    );
    // With no release signal the worker keeps observing until its deadline.
    timeout(REQUEST, release.closed()).await.unwrap();
    assert_eq!(
        submit(&client, &server, id, DISPOSABLE).await,
        UnlockResult::Stale
    );
    assert_eq!(
        submit(&client, &server, next, DISPOSABLE).await,
        UnlockResult::ObservedUnlocked
    );
    assert_eq!(source.lock().unwrap().accepted, 2);
    // A still-connected peer receives explicit Unknown on the same timeout.
    source.lock().unwrap().replace();
    let next = pending(&client, &server).await;
    let (_held, gate) = oneshot::channel();
    source.lock().unwrap().release = Some(gate);
    assert_eq!(
        submit(&client, &server, next, DISPOSABLE).await,
        UnlockResult::Unknown
    );
    assert_eq!(observe(&client, &server).await, Ok(Status::Unavailable));
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn response_drain_does_not_reserve_the_next_publication() {
    let (a, b, server) = tokio::join!(local(false), local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([4; 8])));
    source.lock().unwrap().replace();
    let (stop, task) = start_with_backend(
        &server,
        &[a.id(), b.id()],
        Backend::Simulated(source.clone()),
    );
    let id = pending(&a, &server).await;
    let held = connect(&a, address(&server), CONNECT).await.unwrap();
    let (mut send, mut recv) = held.open_bi().await.unwrap();
    let frame = UnlockRequest::new(id, b"renew fixture").unwrap().frame();
    send.write_all(frame.bytes()).await.unwrap();
    send.finish().unwrap();
    assert_eq!(
        timeout(REQUEST, receive(&mut recv)).await.unwrap().unwrap(),
        Message::UnlockResult(UnlockResult::NewRequest)
    );
    // The first worker waits for peer close after FIN. Keep its connection open.
    let next = pending(&b, &server).await;
    assert_ne!(next, id);
    assert_eq!(
        submit(&b, &server, next, DISPOSABLE).await,
        UnlockResult::ObservedUnlocked
    );
    assert!(held.close_reason().is_none());
    assert_eq!(source.lock().unwrap().accepted, 2);
    held.close(0u32.into(), b"");
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn malformed_padding_is_rejected_before_local_acceptance() {
    let (client, server) = tokio::join!(local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([6; 8])));
    source.lock().unwrap().replace();
    let (stop, task) =
        start_with_backend(&server, &[client.id()], Backend::Simulated(source.clone()));
    let id = pending(&client, &server).await;
    let frame = UnlockRequest::new(id, DISPOSABLE).unwrap().frame();
    let mut invalid = frame.bytes().to_vec();
    *invalid.last_mut().unwrap() = 1;
    let conn = connect(&client, address(&server), CONNECT).await.unwrap();
    let (mut send, _recv) = conn.open_bi().await.unwrap();
    send.write_all(&invalid).await.unwrap();
    send.finish().unwrap();
    assert!(matches!(
        timeout(CONNECT, conn.closed()).await.unwrap(),
        ConnectionError::ApplicationClosed(reason) if reason.error_code == INVALID_EXCHANGE.into()
    ));
    assert_eq!(source.lock().unwrap().accepted, 0);
    assert_eq!(
        submit(&client, &server, id, DISPOSABLE).await,
        UnlockResult::ObservedUnlocked
    );
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn incomplete_and_interrupted_submissions() {
    let (client, server) = tokio::join!(local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([5; 8])));
    source.lock().unwrap().replace();
    let (stop, task) =
        start_with_backend(&server, &[client.id()], Backend::Simulated(source.clone()));
    let id = pending(&client, &server).await;

    let prepared = SubmissionConnection::open(&client, address(&server))
        .await
        .unwrap();
    drop(prepared);
    let frame = UnlockRequest::new(id, DISPOSABLE).unwrap().frame();
    for complete in [false, true] {
        let conn = connect(&client, address(&server), CONNECT).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        if complete {
            send.write_all(frame.bytes()).await.unwrap();
            // Server must wait for FIN even when all declared bytes arrived.
            assert!(!matches!(
                timeout(CONNECT, recv.read(&mut [0])).await.unwrap(),
                Ok(Some(_))
            ));
        } else {
            send.write_all(&frame.bytes()[..frame.bytes().len() - 1])
                .await
                .unwrap();
            send.reset(0u32.into()).unwrap();
        }
        conn.close(0u32.into(), b"");
    }
    assert_eq!(source.lock().unwrap().accepted, 0);

    // Stop the daemon after local acceptance, before the result can be delivered.
    let (_release, gate) = oneshot::channel();
    source.lock().unwrap().release = Some(gate);
    let prepared = SubmissionConnection::open(&client, address(&server))
        .await
        .unwrap();
    let (result, ()) = tokio::join!(
        prepared.submit(id, Passphrase::new(DISPOSABLE.to_vec().into()).unwrap()),
        async {
            wait_for_acceptance(&source, 1).await;
            stop.send(()).unwrap();
            task.await.unwrap();
        }
    );
    assert_eq!(result, Err(peerunlock::network::OutcomeUnknown));
    assert_eq!(source.lock().unwrap().accepted, 1);
}

#[tokio::test]
async fn restart_invalidates_observation_and_rechecks_authorization() {
    let (retained, revoked) = tokio::join!(local(false), local(false));
    let key = SecretKey::generate();
    let mut observed = None;
    for namespace in [1, 2] {
        // Keep the pinned identity across restarts. Let the OS allocate each
        // listener's port so startup doesn't depend on reuse of the old socket.
        let builder = Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()]);
        let server = bind(builder, key.clone()).await.unwrap();
        let source = Arc::new(std::sync::Mutex::new(Simulation::new([namespace; 8])));
        source.lock().unwrap().replace();
        let peers = if namespace == 1 {
            vec![retained.id(), revoked.id()]
        } else {
            vec![retained.id()]
        };
        let (stop, task) = start_with_backend(&server, &peers, Backend::Simulated(source));
        if let Some(old) = observed {
            assert_ne!(pending(&retained, &server).await, old);
            assert_eq!(
                submit(&retained, &server, old, DISPOSABLE).await,
                UnlockResult::Stale
            );
            assert!(matches!(
                SubmissionConnection::open(&revoked, address(&server)).await,
                Err(QueryError::Unauthorized)
            ));
            let mut wrong = address(&server);
            wrong.id = SecretKey::generate().public();
            assert!(matches!(
                SubmissionConnection::open(&retained, wrong).await,
                Err(QueryError::IdentityVerification)
            ));
        } else {
            observed = Some(pending(&revoked, &server).await);
        }
        stop.send(()).unwrap();
        task.await.unwrap();
    }
}

#[tokio::test]
async fn normal_backend_safely_rejects_direct_submission() {
    let (client, server) = tokio::join!(local(false), local(true));
    let (stop, task) = start(&server, &[client.id()]);
    assert_eq!(
        submit(&client, &server, [0; 16], DISPOSABLE).await,
        UnlockResult::Unavailable
    );
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn shutdown_closes_admission_and_allows_an_accepted_result_to_finish() {
    let (client, server) = tokio::join!(local(false), local(true));
    let source = Arc::new(std::sync::Mutex::new(Simulation::new([8; 8])));
    source.lock().unwrap().replace();
    let (stop, task) =
        start_with_backend(&server, &[client.id()], Backend::Simulated(source.clone()));
    let id = pending(&client, &server).await;
    let (release, gate) = oneshot::channel();
    source.lock().unwrap().release = Some(gate);
    let idle = connect(&client, address(&server), CONNECT).await.unwrap();
    // Stream credit witnesses authorization before we signal shutdown.
    let (mut partial, _recv) = timeout(REQUEST, idle.open_bi()).await.unwrap().unwrap();
    partial.write_all(&[0]).await.unwrap();
    let (result, ()) = tokio::join!(submit(&client, &server, id, DISPOSABLE), async {
        wait_for_acceptance(&source, 1).await;
        stop.send(()).unwrap();
        // Closure of an independently admitted idle connection witnesses the cutoff.
        timeout(SHUTDOWN_GRACE, idle.closed()).await.unwrap();
        release.send(()).unwrap();
    });
    assert_eq!(result, UnlockResult::ObservedUnlocked);
    task.await.unwrap();
    assert_eq!(source.lock().unwrap().accepted, 1);
}
