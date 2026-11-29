//! A passphrase owns one bounded allocation. Moving it moves the Vec handle.
use peerunlock_protocol::{MAX_PASSPHRASE, UnlockFrame, UnlockRequest};
use zeroize::Zeroizing;

/// ```compile_fail
/// use peerunlock::secret::Passphrase;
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

    pub(crate) fn into_frame(self, id: [u8; 16]) -> UnlockFrame {
        UnlockRequest::new(id, &self.0)
            .expect("validated passphrase length")
            .frame()
    }
}
