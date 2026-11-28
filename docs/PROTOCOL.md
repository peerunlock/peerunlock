# Protocol proposal (not implemented)

Initial transport: Iroh authenticated QUIC streams. Proposed ALPN: `peerunlock/1`. Pairing is an explicit out-of-band exchange of public endpoint identities; no trust on first use. Discovery supplies addresses, never authority.

Proposed messages: StatusRequest, StatusResponse, UnlockRequest, UnlockResult. Use length-prefixed CBOR with strict limits; exact schema and encoding remain to be specified before implementation. Only one explicitly configured unlock target in v1. No persistent remote key storage.

The client verifies the pinned endpoint before prompting for a passphrase. The daemon verifies the client allowlist before accepting application messages. Unlock attempts are serialized, bounded and associated with the current pending local unlock request. The server confirms actual mapped-device state before reporting success; connection loss is not success. No remote commands or arbitrary paths.

Before stabilizing the protocol, define message schemas, limits, timeouts, retry behavior, secret handling, and interoperability test vectors. Test unauthorized peers, malformed frames, wrong passwords, stale requests, and local unlock races.
