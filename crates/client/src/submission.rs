use std::time::Duration;

use iroh::{
    Endpoint, EndpointAddr,
    endpoint::{RecvStream, SendStream},
};
use peerunlock_protocol::{MAX_PASSPHRASE, Message, UnlockFrame, UnlockRequest, UnlockResult};
use tokio::time::timeout;
use zeroize::Zeroizing;

use super::{PeerConnection, QueryError, connect, open_stream};
use peerunlock_core::network::{CONNECT, REQUEST, RESULT_WAIT, receive};

/// ```compile_fail
/// use peerunlock_client::Passphrase;
/// fn log(input: &Passphrase) { eprintln!("{input:?}"); }
/// ```
pub struct Passphrase(Zeroizing<Vec<u8>>);

impl Passphrase {
    pub fn new(bytes: Zeroizing<Vec<u8>>) -> Result<Self, &'static str> {
        if !(1..=MAX_PASSPHRASE).contains(&bytes.len()) {
            return Err("passphrase must contain 1 to 255 bytes");
        }
        Ok(Self(bytes))
    }

    fn into_frame(self, id: [u8; 16]) -> UnlockFrame {
        UnlockRequest::new(id, &self.0)
            .expect("validated passphrase length")
            .frame()
    }
}

/// A second, fully authenticated connection with an authorized stream. No
/// application bytes have been written. Consuming self prevents a second send.
pub struct SubmissionConnection {
    _conn: PeerConnection,
    send: SendStream,
    recv: RecvStream,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OutcomeUnknown;

impl SubmissionConnection {
    pub async fn open(ep: &Endpoint, addr: EndpointAddr) -> Result<Self, QueryError> {
        let conn = connect(ep, addr, CONNECT).await?;
        let (send, recv) = timeout(REQUEST, open_stream(&conn))
            .await
            .map_err(|_| QueryError::TimedOut)??;
        Ok(Self {
            _conn: conn,
            send,
            recv,
        })
    }

    pub async fn submit(
        self,
        id: [u8; 16],
        secret: Passphrase,
    ) -> Result<UnlockResult, OutcomeUnknown> {
        self.submit_with_result_wait(id, secret, RESULT_WAIT).await
    }

    async fn submit_with_result_wait(
        mut self,
        id: [u8; 16],
        secret: Passphrase,
        result_wait: Duration,
    ) -> Result<UnlockResult, OutcomeUnknown> {
        let write = timeout(REQUEST, async {
            let frame = secret.into_frame(id);
            self.send.write_all(frame.bytes()).await.ok()?;
            self.send.finish().ok()
        })
        .await;
        if matches!(write, Ok(Some(()))) {
            match timeout(result_wait, receive(&mut self.recv)).await {
                Ok(Ok(Message::UnlockResult(result))) => Ok(result),
                _ => Err(OutcomeUnknown),
            }
        } else {
            Err(OutcomeUnknown)
        }
    }
}

#[cfg(test)]
mod tests;
