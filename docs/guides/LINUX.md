# Install the Linux client

[Install with Nix](https://github.com/peerunlock/peerunlock-nixos#install-the-client)
using the tag matching your server, or follow the standalone instructions
below. You don't need `peerunlockd` on your client.

## Download the standalone client

Run `uname -m` on the client. Choose the [release matching your server](README.md#matching-releases). Download its **client** archive and `SHA256SUMS` into a new, empty directory. [PeerUnlock releases](https://github.com/peerunlock/peerunlock/releases)

| Output | Client archive |
| --- | --- |
| `x86_64` | `peerunlock-<tag>-x86_64-linux-musl.tar.gz` |
| `aarch64` | `peerunlock-<tag>-aarch64-linux-musl.tar.gz` |

These are self-contained, statically linked musl executables. The client runs without Nix or a separately installed musl runtime on the qualified Linux architectures. An ARM64 Linux guest that reports a Neoverse V1, V2 or V3 CPU must expose its SHA3 instructions. If the hypervisor masks them, the executable can terminate during hybrid key establishment. That CPU configuration is unsupported.

## Verify and install

In the download directory, check the archive before extracting it. If your
server uses a different release, replace `v0.1.3` with its tag, including
the leading `v`. Select only the checksum for the archive you downloaded.

```sh
archive="peerunlock-v0.1.3-$(uname -m)-linux-musl.tar.gz"
entry=$(awk -v name="$archive" 'NF == 2 && $2 == name' SHA256SUMS) &&
  test -n "$entry" &&
  printf '%s\n' "$entry" | sha256sum --check -
```

Continue only if your exact archive name is followed by `OK`. A missing
entry fails the check without printing a result. The checksum establishes
agreement with the manifest. Publisher identity depends on how you obtained
and authenticated that manifest.

```sh
tar -xzf "$archive" peerunlock LICENSES.txt
./peerunlock --version
mkdir -p "$HOME/.local/bin"
install -m 0755 peerunlock "$HOME/.local/bin/peerunlock"
export PATH="$HOME/.local/bin:$PATH"
peerunlock --version
```

Expect `peerunlock` followed by the selected version without its leading `v`. Keep `LICENSES.txt` with any copy you redistribute. Include the bin directory in your shell's PATH for future sessions, or use the executable's full path.

Continue with [setting up the two machines](QUICKSTART.md#set-up-the-two-machines) to create your private identity, authorize its public ID on the server and enroll the server on this client.
