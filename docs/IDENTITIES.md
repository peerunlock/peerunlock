# Identity storage and provisioning

This document describes the current file-based identity implementation.
For the basic commands, see the [README](../README.md#persistent-identities).

Both `init` and `id` print only the public endpoint ID and a newline to stdout.
Successful `init` also reports the identity file location on stderr.

The client defaults to `$XDG_CONFIG_HOME/peerunlock/identity.key`, falling back to
`$HOME/.config/peerunlock/identity.key` when `XDG_CONFIG_HOME` is unset or empty.
These base directories must be absolute. The daemon defaults to
`/var/lib/peerunlockd/identity.key`, independently of the user's environment.
Both commands accept `--identity-file PATH` before or after the command. This
also supports externally provisioned files and unprivileged development:

```sh
peerunlockd --identity-file /private/development/server.key init
peerunlockd --identity-file /private/development/server.key id
```

The identity file is exactly 32 raw binary bytes: Iroh's Ed25519 secret seed,
loaded with `SecretKey::from_bytes`. It has no text encoding, newline, header or
encryption. External provisioning must use this format and a file owned by the
invoking user with mode `0600` or `0400`. All 32-byte seeds are valid; the format
detects wrong lengths but cannot detect corruption that preserves the length.
Back up private identities securely and verify public IDs through a trusted
channel. Changing a seed changes the public identity.

Initialization creates missing directories with mode `0700` (subject to umask)
and a private file with mode `0600` (subject to umask). The immediate creation
directory must be owned by the invoking user, must not be a symlink and must not
be writable by group or others. Files are fully written and synced before atomic
publication that refuses to replace any existing entry, including malformed
files and dangling symlinks. A failure after publication may leave a complete
identity; inspect it with `id` before retrying. Filesystems must support these
publication and sync operations.

Loading rejects symlinks at the final file component, special files, wrong
ownership, unsafe modes and wrong lengths. Reads are bounded. Errors go to
stderr with a failing exit status; they never create a replacement or change
permissions. Parent paths and ancestor directories must be trusted and protected
against replacement; this is not a sandbox against hostile local filesystem
changes. Use a private location outside the repository and Nix store. Secret
buffers are cleared on drop on a best-effort basis; process memory and filesystem
storage are not protected against a compromised host.

Plaintext server identity files can be copied by physical attackers, allowing
server impersonation. This development step provides no TPM protection, initrd
credential provisioning or hardware/boot integrity assurance. Never put client
private identities or disk secrets in an initrd, or plaintext private identities
in the Nix store. See the [threat model](THREAT-MODEL.md).
