//! Canonical frames for the peerunlock/1 ALPN.

use zeroize::Zeroizing;

pub const ALPN: &[u8] = b"peerunlock/1";
pub const MAX_PUBLIC_PAYLOAD: usize = 20;
pub const MAX_PASSPHRASE: usize = 255;
// Array, discriminant, ID header, ID, bstr(256) header, length byte, padded slot.
pub const UNLOCK_PAYLOAD_LEN: usize = 3 + 16 + 3 + 1 + MAX_PASSPHRASE;
pub const DENIED: u32 = 1;
pub const INVALID_EXCHANGE: u32 = 2;

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Status {
    Unavailable,
    NotAwaiting,
    Awaiting([u8; 16]),
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
#[repr(u8)]
pub enum UnlockResult {
    ObservedUnlocked = 0,
    NewRequest = 1,
    Stale = 2,
    /// No eligible remote unlock request exists for the target.
    NoPending = 3,
    /// The backend is temporarily busy and rejected this submission.
    Busy = 4,
    Unavailable = 5,
    UnsupportedPassphrase = 6,
    Unknown = 7,
}

impl UnlockResult {
    fn decode(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::ObservedUnlocked,
            1 => Self::NewRequest,
            2 => Self::Stale,
            3 => Self::NoPending,
            4 => Self::Busy,
            5 => Self::Unavailable,
            6 => Self::UnsupportedPassphrase,
            7 => Self::Unknown,
            _ => return None,
        })
    }
}

/// An encoded submission owns one allocation that is erased on drop.
/// ```compile_fail
/// use peerunlock_protocol::UnlockFrame;
/// fn log(frame: &UnlockFrame) { eprintln!("{frame:?}"); }
/// ```
pub struct UnlockFrame(Zeroizing<Vec<u8>>);

impl UnlockFrame {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A validated view borrowing the passphrase without its padding.
/// ```compile_fail
/// use peerunlock_protocol::UnlockRequest;
/// fn log(input: &UnlockRequest<'_>) { eprintln!("{input:?}"); }
/// ```
pub struct UnlockRequest<'a> {
    pub id: [u8; 16],
    passphrase: &'a [u8],
}

impl<'a> UnlockRequest<'a> {
    pub fn new(id: [u8; 16], passphrase: &'a [u8]) -> Option<Self> {
        (1..=MAX_PASSPHRASE)
            .contains(&passphrase.len())
            .then_some(Self { id, passphrase })
    }

    pub fn passphrase(&self) -> &[u8] {
        self.passphrase
    }

    pub fn frame(&self) -> UnlockFrame {
        let frame_len = 4 + UNLOCK_PAYLOAD_LEN;
        let mut bytes = Zeroizing::new(Vec::with_capacity(frame_len));
        bytes.extend_from_slice(&(UNLOCK_PAYLOAD_LEN as u32).to_be_bytes());
        bytes.extend_from_slice(&[0x83, 4, 0x50]);
        bytes.extend_from_slice(&self.id);
        bytes.extend_from_slice(&[0x59, 0x01, 0x00]); // definite 256-byte string
        bytes.push(self.passphrase.len() as u8);
        bytes.extend_from_slice(self.passphrase);
        bytes.resize(frame_len, 0);
        UnlockFrame(bytes)
    }

    pub fn decode_payload(payload: &'a [u8]) -> Option<Self> {
        if payload.len() != UNLOCK_PAYLOAD_LEN {
            return None;
        }
        let fields = payload.strip_prefix(&[0x83, 4, 0x50])?;
        let (id, field) = fields.split_at_checked(16)?;
        let [0x59, 0x01, 0x00, length, slot @ ..] = field else {
            return None;
        };
        let (passphrase, padding) = slot.split_at_checked(usize::from(*length))?;
        if padding.iter().any(|&byte| byte != 0) {
            return None;
        }
        Self::new(id.try_into().ok()?, passphrase)
    }
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Message {
    Ping,
    Pong,
    StatusRequest,
    StatusResponse(Status),
    UnlockResult(UnlockResult),
}

impl Message {
    pub fn frame(self) -> Vec<u8> {
        // Definite CBOR arrays of two/three elements. 0x50 introduces a
        // definite 16-byte byte string for an awaiting status.
        let payload: &[u8] = match self {
            Self::UnlockResult(result) => &[0x82, 5, result as u8],
            Self::Ping => &[0],
            Self::Pong => &[1],
            Self::StatusRequest => &[2],
            Self::StatusResponse(Status::Unavailable) => &[0x82, 3, 0],
            Self::StatusResponse(Status::NotAwaiting) => &[0x82, 3, 1],
            Self::StatusResponse(Status::Awaiting(_)) => &[0x83, 3, 2, 0x50],
        };
        let mut frame = Vec::with_capacity(4 + MAX_PUBLIC_PAYLOAD);
        frame.extend_from_slice(&[0; 4]);
        frame.extend_from_slice(payload);
        if let Self::StatusResponse(Status::Awaiting(id)) = self {
            frame.extend_from_slice(&id);
        }
        let length = (frame.len() - 4) as u32;
        frame[..4].copy_from_slice(&length.to_be_bytes());
        frame
    }

    pub fn decode_payload(payload: &[u8]) -> Option<Self> {
        Some(match payload {
            [0x82, 5, code] => Self::UnlockResult(UnlockResult::decode(*code)?),
            [0] => Self::Ping,
            [1] => Self::Pong,
            [2] => Self::StatusRequest,
            [0x82, 3, 0] => Self::StatusResponse(Status::Unavailable),
            [0x82, 3, 1] => Self::StatusResponse(Status::NotAwaiting),
            [0x83, 3, 2, 0x50, id @ ..] => {
                Self::StatusResponse(Status::Awaiting(id.try_into().ok()?))
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests;
