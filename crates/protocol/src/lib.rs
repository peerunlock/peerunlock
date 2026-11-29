//! Canonical frames for the peerunlock/1 ALPN.

pub const ALPN: &[u8] = b"peerunlock/1";
pub const MAX_PAYLOAD: usize = 20;
pub const DENIED: u32 = 1;
pub const INVALID_EXCHANGE: u32 = 2;

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Status {
    Unavailable,
    NotAwaiting,
    Awaiting([u8; 16]),
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Message {
    Ping,
    Pong,
    StatusRequest,
    StatusResponse(Status),
}

impl Message {
    pub fn frame(self) -> Vec<u8> {
        // Definite CBOR arrays of two/three elements. 0x50 introduces a
        // definite 16-byte byte string. Only its contents vary at runtime.
        let payload: &[u8] = match self {
            Self::Ping => &[0],
            Self::Pong => &[1],
            Self::StatusRequest => &[2],
            Self::StatusResponse(Status::Unavailable) => &[0x82, 3, 0],
            Self::StatusResponse(Status::NotAwaiting) => &[0x82, 3, 1],
            Self::StatusResponse(Status::Awaiting(_)) => &[0x83, 3, 2, 0x50],
        };
        let mut frame = Vec::with_capacity(4 + MAX_PAYLOAD);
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
mod tests {
    use super::*;

    #[test]
    fn wire_vectors() {
        assert_eq!(ALPN, b"peerunlock/1");
        let id = std::array::from_fn(|i| i as u8);
        for (message, frame) in [
            (Message::Ping, vec![0, 0, 0, 1, 0]),
            (Message::Pong, vec![0, 0, 0, 1, 1]),
            (Message::StatusRequest, vec![0, 0, 0, 1, 2]),
            (
                Message::StatusResponse(Status::Unavailable),
                vec![0, 0, 0, 3, 0x82, 3, 0],
            ),
            (
                Message::StatusResponse(Status::NotAwaiting),
                vec![0, 0, 0, 3, 0x82, 3, 1],
            ),
            (
                Message::StatusResponse(Status::Awaiting(id)),
                vec![
                    0, 0, 0, 20, 0x83, 3, 2, 0x50, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
                    14, 15,
                ],
            ),
        ] {
            assert_eq!(message.frame(), frame);
            assert_eq!(Message::decode_payload(&frame[4..]), Some(message));
            for end in 4..frame.len() {
                assert_eq!(Message::decode_payload(&frame[4..end]), None);
            }
            let mut extra = frame[4..].to_vec();
            extra.push(0);
            assert_eq!(Message::decode_payload(&extra), None);
        }
    }

    #[test]
    fn rejects_unknown_ambiguous_and_inconsistent_payloads() {
        let mut pending = Message::StatusResponse(Status::Awaiting([0; 16])).frame();
        for status_without_id in [0, 1] {
            pending[6] = status_without_id;
            assert_eq!(Message::decode_payload(&pending[4..]), None);
        }
        for payload in [
            &[4][..],
            &[0x18, 2],
            &[0x82, 3, 4],
            &[0x82, 4, 0],
            &[0x82, 3, 2],
            &[0x83, 3, 0, 0xf6],
            &[0x83, 3, 1, 0x40],
            &[0x83, 3, 2, 0x40],
            &[0x9f, 3, 0, 0xff],
            &[0x98, 2, 3, 0],
            &[0x82, 3, 0x18, 0],
            &[0xa2, 3, 0, 3, 1],
            &[0x82, 3, 0x81, 0],
            &[0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ] {
            assert_eq!(Message::decode_payload(payload), None);
        }
    }
}
