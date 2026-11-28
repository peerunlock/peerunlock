//! Shared protocol identifiers. No wire format is implemented yet.

/// Proposed application protocol identifier for Iroh.
pub const ALPN: &[u8] = b"peerunlock/1";

#[cfg(test)]
mod tests {
    #[test]
    fn protocol_identifier_is_stable() {
        assert_eq!(super::ALPN, b"peerunlock/1");
    }
}
