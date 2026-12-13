# Security policy

PeerUnlock releases are experimental. No version is currently supported for production use.
Use [matching releases](docs/guides/README.md#matching-releases) and keep independent console recovery available.

For a lost device or suspected identity compromise, [revoke or replace the identity](docs/guides/MANAGING-IDENTITIES.md#revoke-or-replace-an-identity).
For a failed or uncertain unlock, [check the server independently](docs/guides/TROUBLESHOOTING.md) before trying again.

Please report vulnerabilities privately through [GitHub private reporting](https://github.com/peerunlock/peerunlock/security/advisories/new) when available. If unavailable, contact a maintainer privately to arrange a secure reporting channel. Do not post secrets or exploit details in public issues.

Never include real LUKS keys, private identities, or unredacted logs in reports or test fixtures.
