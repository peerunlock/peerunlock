# PeerUnlock design principles

1. **User control.** The operator chooses which servers to trust, which clients may connect and when to submit a passphrase. Each remote unlock requires an explicit decision.
2. **Device independence.** The operator can enroll several clients, use any authorized one for an unlock and revoke each independently. Desktop and laptop clients are first-class alongside future mobile clients.
3. **Platform independence.** Clients and servers can run different operating systems. Keep the protocol and application implementation independent of distribution-specific tooling, packaging and bootloaders. Prefer standard operating system interfaces. Early-boot networking, credential provisioning, Secure Boot and service integration belong to the deployment environment. Preserve the same security guarantees across integrations and publish the qualification limits for each supported platform.
4. **Infrastructure independence.** Operators can connect peers directly. Discovery and relays can provide reachability without holding disk secrets or deciding whom to trust. Unlocking must remain possible without a project-operated service.
5. **Security by design.** Use established authenticated encryption, verify enrolled peer identities and bound early-boot requests. Keep disk secrets under the operator's control and limit the daemon to the configured unlock target.
6. **Independent recovery.** An operator at the console must be able to unlock even if every client is lost, the network is offline or the remote daemon fails.
7. **Optional integrations.** Operators can enable or remove integrations without changing how they authorize an unlock. Operators may receive a notification on one device and unlock from another. They can also unlock with notifications disabled. An alert grants no unlock authority.
8. **Simplicity.** Keep the early-boot service small enough to audit. Add a dependency, transport or abstraction only when a concrete unlocking need justifies its cost.
9. **Honest behavior.** Report what the daemon observed. Distinguish a verified disk unlock from boot completion, report an ambiguous submission as unknown and leave any retry to the operator. Describe what an authenticated peer identity proves and where that assurance ends.

The current security assumptions and their limits are documented in the [threat model](THREAT-MODEL.md).
