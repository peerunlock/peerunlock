use super::*;
use std::task::{Context, Waker};

async fn client() -> Client {
    Client::open(SecretKey::generate(), true, None)
        .await
        .unwrap()
}

#[tokio::test]
async fn cutoff_cancels_even_before_first_changed_and_waits_for_last_owner() {
    let client = client().await;
    let mut operation = client.admit().unwrap();
    let mut first = Box::pin(client.shutdown());
    assert!(
        first
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    drop(first);
    assert!(matches!(client.admit(), Err(QueryError::Cancelled)));
    assert!(operation.cancel.has_changed().unwrap());
    operation.cancel.changed().await.unwrap();

    // No waiter drives cleanup. Hold one admitted operation until close finishes.
    timeout(CONNECT, async {
        while !operation.endpoint.is_closed() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(!client.settled.has_changed().unwrap());
    assert_eq!(client.cancel.receiver_count(), 1);
    let mut second = Box::pin(client.shutdown());
    assert!(
        second
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    drop(operation);
    assert_eq!(client.cancel.receiver_count(), 0);
    assert_eq!(timeout(CONNECT, second).await.unwrap(), Ok(()));
    assert!(client.ready.lock().unwrap().is_none());
    assert_eq!(client.shutdown().await, Ok(()));
}

#[tokio::test]
async fn interrupted_upstream_close_cannot_be_mistaken_for_settlement() {
    let client = client().await;
    let op = client.admit().unwrap();
    // Inject 50A's broken close state. On this single-thread executor the
    // actor cannot finish until we yield, so dropping here interrupts close.
    let mut close = Box::pin(op.endpoint.close());
    let mut cx = Context::from_waker(Waker::noop());
    assert!(close.as_mut().poll(&mut cx).is_pending());
    drop(close);
    assert!(!op.endpoint.is_closed());
    assert_eq!(
        timeout(CONNECT, client.shutdown()).await.unwrap(),
        Err(ShutdownFailed)
    );
    assert_eq!(client.cancel.receiver_count(), 1);
    drop(op);
    assert_eq!(client.shutdown().await, Err(ShutdownFailed));
    assert!(matches!(client.admit(), Err(QueryError::Cancelled)));
}

#[tokio::test]
async fn lost_cleanup_owner_is_permanent_failure() {
    let client = client().await;
    let owner = client.ready.lock().unwrap().take().unwrap();
    let task = tokio::spawn(async move {
        let _owner = owner;
        panic!("injected cleanup failure");
    });
    let (panic, a, b) = tokio::join!(task, client.shutdown(), client.shutdown());
    assert!(panic.unwrap_err().is_panic());
    assert_eq!((a, b), (Err(ShutdownFailed), Err(ShutdownFailed)));
    assert_eq!(client.shutdown().await, Err(ShutdownFailed));
    assert!(matches!(client.admit(), Err(QueryError::Cancelled)));
}

#[test]
fn stopped_opening_runtime_cannot_report_success() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = runtime.block_on(client());
    drop(runtime);
    for _ in 0..2 {
        let mut shutdown = Box::pin(client.shutdown());
        assert_eq!(
            shutdown
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop())),
            std::task::Poll::Ready(Err(ShutdownFailed))
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn racing_admission_either_subscribes_or_is_rejected() {
    use std::sync::Arc;
    use tokio::sync::Barrier;

    let client = Arc::new(client().await);
    let mut held = client.admit().unwrap();
    let start = Arc::new(Barrier::new(3));
    let mut waiters = Vec::new();
    for _ in 0..2 {
        let client = client.clone();
        let start = start.clone();
        waiters.push(tokio::spawn(async move {
            start.wait().await;
            client.shutdown().await
        }));
    }
    timeout(CONNECT, async {
        start.wait().await;
        match client.admit() {
            Ok(mut op) => op.cancel.changed().await.unwrap(),
            Err(error) => assert_eq!(error, QueryError::Cancelled),
        }
        held.cancel.changed().await.unwrap();
        for waiter in &waiters {
            assert!(!waiter.is_finished());
        }
        drop(held);
        for waiter in waiters {
            waiter.await.unwrap().unwrap();
        }
        assert!(matches!(client.admit(), Err(QueryError::Cancelled)));
    })
    .await
    .unwrap();
}
