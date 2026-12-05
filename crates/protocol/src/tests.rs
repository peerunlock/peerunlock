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
                0, 0, 0, 20, 0x83, 3, 2, 0x50, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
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
fn fixed_unlock_frame_vectors() {
    let id = std::array::from_fn(|i| i as u8);
    let mut vector = vec![
        0, 0, 1, 0x16, 0x83, 4, 0x50, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0x59,
        1, 0, 4, b'd', b'e', b'm', b'o',
    ];
    vector.extend_from_slice(&[0; 251]);
    assert!(UnlockRequest::new(id, b"demo").unwrap().frame().bytes() == vector);
    for len in 1..=255 {
        let mut disposable = vec![0xa5; len];
        disposable[len - 1] = 0; // A trailing NUL belongs to the passphrase.
        let frame = UnlockRequest::new(id, &disposable).unwrap().frame();
        let bytes = frame.bytes();
        assert_eq!(bytes.len(), 282);
        assert_eq!(&bytes[..4], &[0, 0, 1, 0x16]);
        assert_eq!(bytes[26] as usize, len);
        assert!(bytes[27..27 + len] == disposable);
        assert!(bytes[27 + len..].iter().all(|&byte| byte == 0));
        let decoded = UnlockRequest::decode_payload(&bytes[4..]).unwrap();
        assert_eq!(decoded.id, id);
        assert!(decoded.passphrase() == disposable);
        assert!(Message::decode_payload(&bytes[4..]).is_none());
    }
    assert!(UnlockRequest::new(id, &[]).is_none());
    assert!(UnlockRequest::new(id, &[0; 256]).is_none());
}

#[test]
fn rejects_malformed_padded_submissions() {
    let frame = UnlockRequest::new([0; 16], b"demo").unwrap().frame();
    let valid = &frame.bytes()[4..];
    for end in 0..valid.len() {
        assert!(UnlockRequest::decode_payload(&valid[..end]).is_none());
    }
    let mut extra = valid.to_vec();
    extra.push(0);
    assert!(UnlockRequest::decode_payload(&extra).is_none());
    for (offset, invalid) in [
        (0, 0x82),
        (0, 0x84),
        (0, 0x9f),
        (1, 5),
        (2, 0x4f),
        (2, 0x70),
        (19, 0x58),
        (19, 0x5f),
        (20, 0),
        (21, 1),
        (22, 0),
        (22, 3), // zero length or nonzero byte in the new padding
        (27, 1),
        (valid.len() - 1, 1), // first and last padding bytes
    ] {
        let mut payload = valid.to_vec();
        payload[offset] = invalid;
        assert!(UnlockRequest::decode_payload(&payload).is_none());
    }
    let mut empty = valid.to_vec();
    empty[22..].fill(0);
    assert!(UnlockRequest::decode_payload(&empty).is_none());

    // The passphrase must occupy the full padded field.
    let mut unpadded = valid[..19].to_vec();
    unpadded.extend_from_slice(b"\x44demo");
    assert!(UnlockRequest::decode_payload(&unpadded).is_none());
}

#[test]
fn unlock_result_vectors() {
    use UnlockResult::*;
    for (code, result) in [
        (0, ObservedUnlocked),
        (1, NewRequest),
        (2, Stale),
        (3, NoPending),
        (4, Busy),
        (5, Unavailable),
        (6, UnsupportedPassphrase),
        (7, Unknown),
    ] {
        let frame = [0, 0, 0, 3, 0x82, 5, code];
        let message = Message::UnlockResult(result);
        assert_eq!(message.frame(), frame);
        assert_eq!(Message::decode_payload(&frame[4..]), Some(message));
    }
    for code in 8..=255 {
        assert!(Message::decode_payload(&[0x82, 5, code]).is_none());
    }
    for payload in [
        &[0x82, 5][..],
        &[0x82, 5, 7, 0],
        &[0x83, 5, 7, 0],
        &[0x82, 5, 0x18, 7],
    ] {
        assert!(Message::decode_payload(payload).is_none());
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
