# Identity storage and provisioning

This reference covers desktop CLI and daemon files. For phone storage, see
[Android security](https://github.com/peerunlock/peerunlock-android#security).
For the basic commands, see the [quickstart](guides/QUICKSTART.md#set-up-the-two-machines).

Both `init` and `id` print only the public endpoint ID and a newline to stdout.
Successful `init` also reports the identity file location on stderr.

The canonical public ID is Iroh's native spelling of the 32-byte
public key as 64 lowercase hexadecimal characters. This fixed length and
native format allow direct use with Iroh tools. Most routine commands use
enrolled aliases. Base58 offers too little practical benefit to justify an
additional encoding dependency or conversion layer.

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

These Ed25519 keys authenticate the endpoints. The transport establishes fresh
hybrid session keys for each connection using `X25519MLKEM768`. Pairing still
pins the Ed25519 public ID. [Transport and trust](PROTOCOL.md#transport-and-trust)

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

For installation-time `identityFile`, the root installer checks every directory
from `/` and reads through a descriptor pinned to the selected inode. Use a
singly linked 32-byte regular file, root-owned, mode 0400 or 0600, with
root-owned directory ancestry protected from group and other writes. Use the
physical pathname with no symlink components. Keep trusted writers idle
during installation. An accepted file still needs an independent public-ID
check. Existing installations must account for older generation-specific
appenders before rebuilding. [NixOS installation and migration](NIXOS.md#upgrading-from-the-historical-appender)

Plaintext server identity files can be copied by physical attackers, allowing
server impersonation. For initrd installation or externally provisioned credentials see the [NixOS guide](NIXOS.md). File loading does not establish hardware or boot integrity. Never put client
private identities or disk secrets in an initrd, or plaintext private identities
in the Nix store. See the [threat model](THREAT-MODEL.md).

## Server enrollment

The client stores up to 1,024 pins in `servers.tsv` inside the enrollment
directory. The first line is `name<TAB>endpoint-id`, followed by one
newline-terminated, tab-separated alias and public Iroh ID per line.
PeerUnlock writes canonical hex IDs. An absent store is empty. Invalid or
duplicate rows, bad permissions and read failures abort the whole operation.
Back up verified pins when migrating clients.

Use a private local filesystem directory owned by the invoking user (0700).
The data file must be owned by that user with mode 0600 or 0400. The client
trusts the administrator who supplies the process root (`/`). If its owner
appears as another UID, as can happen in a build namespace, `/` must deny
write access to group and others. Every directory component below `/` must
be a real directory owned by the user or root. Writable shared ancestors
require the sticky bit, as on /tmp. Symlinks and `..`
components in the store path are rejected. Use the physical path with
`--enrollment-dir` if your configuration path includes symlinks.

Writers lock the directory, validate the complete table and sync a private
temporary file before atomically replacing the table and syncing the directory.
Readers see a complete version. Use a filesystem with advisory directory
locking, atomic rename and directory sync. Modify pins with the CLI so writers
share the lock. If a sync fails after publication, inspect `peerunlock list`
before retrying. The account owner and root are trusted to control these pins.
