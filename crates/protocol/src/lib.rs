//! Canonical Ping/Pong frames for the peerunlock/1 ALPN.

pub const ALPN: &[u8] = b"peerunlock/1";
pub const LENGTH_PREFIX: [u8; 4] = 1u32.to_be_bytes();
pub const FRAME_SIZE: usize = LENGTH_PREFIX.len() + 1;

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Message {
    Ping,
    Pong,
}

impl Message {
    pub fn frame(self) -> [u8; FRAME_SIZE] {
        let id = match self {
            Self::Ping => 0,
            Self::Pong => 1,
        };
        let [a, b, c, d] = LENGTH_PREFIX;
        [a, b, c, d, id]
    }

    pub fn decode(frame: &[u8]) -> Option<Self> {
        match frame.strip_prefix(&LENGTH_PREFIX)? {
            [0] => Some(Self::Ping),
            [1] => Some(Self::Pong),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_vectors() {
        assert_eq!(ALPN, b"peerunlock/1");
        for (message, frame) in [
            (Message::Ping, [0, 0, 0, 1, 0]),
            (Message::Pong, [0, 0, 0, 1, 1]),
        ] {
            assert_eq!(message.frame(), frame);
            assert_eq!(Message::decode(&frame), Some(message));
            for len in 0..FRAME_SIZE {
                assert_eq!(Message::decode(&frame[..len]), None);
            }
        }
        for frame in [
            &[0, 0, 0, 1, 2][..],
            &[0xff; 5],
            &[0, 0, 0, 0],
            &[0, 0, 0, 1, 0x80],
            &[0, 0, 0, 2, 0x18, 0],
            &[0, 0, 0, 1, 0, 1],
        ] {
            assert_eq!(Message::decode(frame), None);
        }
    }
}
