# Install the Apple Silicon client

Use a native Apple Silicon terminal (`uname -m` prints `arm64`). The standalone client runs without Nix. Native hosted checks used macOS 15.8.2, and a standalone client ran on a physical Apple Silicon Mac. Older macOS releases remain unqualified. There is no Intel Mac client.

With Nix, install the published client from the official distribution flake at the tag matching your server. [Install with Nix](../../README.md#install-with-nix)

## Download the standalone client

Select the published tag that matches your server. Download its `peerunlock-<tag>-aarch64-darwin.zip` and `SHA256SUMS`. Put both in a new directory in your home folder where you want to keep the client. Open Terminal in that directory. [PeerUnlock releases](https://github.com/peerunlock/peerunlock/releases)

## Verify and extract

Replace `<tag>` with the selected tag, including the leading `v`. Select the manifest row for this download and check it with the macOS SHA-256 utility.

```sh
archive="peerunlock-<tag>-aarch64-darwin.zip"
awk -v name="$archive" '$2 == name' SHA256SUMS | shasum -a 256 -c -
```

Continue only if the exact ZIP name is followed by `OK`. The check establishes that the ZIP matches the manifest. An independent publisher identity would require a separately authenticated source for the digest or signature.

```sh
unzip "$archive" peerunlock LICENSES.txt
./peerunlock --version
```

If the shell reports `permission denied` because the executable bit was lost in extraction or transfer, run `chmod u+x ./peerunlock` and try the version command again. Keep `LICENSES.txt` alongside the executable.

## If macOS blocks the first run

The client has an ad hoc signature with no Developer ID team identity. Notarization is deferred. If macOS reports an unidentified developer or says it cannot check the file, confirm that you trust the release source and that the checksum matched. After trying to launch this binary, open **System Settings → Privacy & Security**. Find the blocked PeerUnlock item, choose **Open Anyway**, and confirm the prompt for this executable. If macOS reports malware or damage, stop and check the download and its source. [Apple's instructions for opening downloaded software](https://support.apple.com/en-us/102445)

Run `./peerunlock --version` again and expect `peerunlock` followed by the selected version without its leading `v`. To use the remaining guides as written, expose the verified executable on your PATH. For a fresh installation, run these commands in its permanent directory.

```sh
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/peerunlock" "$HOME/.local/bin/peerunlock"
export PATH="$HOME/.local/bin:$PATH"
peerunlock --version
```

Keep the bin directory on PATH in future sessions. You can also stay in this directory and use `./peerunlock` wherever the guides say `peerunlock`. Follow [your first remote unlock](QUICKSTART.md) to create the Mac's identity, pair with the verified server and enter the passphrase at the interactive prompt.
