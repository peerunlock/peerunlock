# Install the Linux client

With Nix, install the published client from the official distribution flake at the tag matching your server. The Nix instructions also cover source builds for development. [Install with Nix](../../README.md#install-with-nix)

## Download the standalone client

Run `uname -m` on the laptop. Select the published tag that matches your server. Download its **client** archive and `SHA256SUMS` into a new, empty directory. [PeerUnlock releases](https://github.com/peerunlock/peerunlock/releases)

| Output | Client archive |
| --- | --- |
| `x86_64` | `peerunlock-<tag>-x86_64-linux-musl.tar.gz` |
| `aarch64` | `peerunlock-<tag>-aarch64-linux-musl.tar.gz` |

These are self-contained, statically linked musl executables. The client runs without Nix or a separately installed musl runtime on the qualified Linux architectures. Native candidates ran on Ubuntu, and the x86_64 client was also used on Linux Mint. An ARM64 Linux guest that reports a Neoverse V1, V2 or V3 CPU must expose its SHA3 instructions. If the hypervisor masks them, the executable can terminate during hybrid key establishment. That CPU configuration is unsupported.

## Verify and install

In the download directory, replace `<tag>` with the selected tag, including the leading `v`. Verify the archive before extracting it. With only the selected archive present, GNU `sha256sum` can skip the four other filenames in the release manifest.

```sh
archive="peerunlock-<tag>-$(uname -m)-linux-musl.tar.gz"
sha256sum --check --ignore-missing SHA256SUMS
```

Continue only if your exact archive name is followed by `OK`. A checksum establishes agreement with the manifest. Publisher identity depends on how you obtained and authenticated that manifest.

```sh
tar -xzf "$archive" peerunlock LICENSES.txt
./peerunlock --version
mkdir -p "$HOME/.local/bin"
install -m 0755 peerunlock "$HOME/.local/bin/peerunlock"
export PATH="$HOME/.local/bin:$PATH"
peerunlock --version
```

Expect `peerunlock` followed by the selected version without its leading `v`. Keep `LICENSES.txt` with any copy you redistribute. Include the bin directory in your shell's PATH for future sessions, or use the executable's full path.

Continue with [setting up the two machines](QUICKSTART.md#set-up-the-two-machines) to create your private identity, authorize its public ID on the server and enroll the server on the laptop.
