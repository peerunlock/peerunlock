# Install the Apple Silicon client

Use a native Apple Silicon terminal (`uname -m` prints `arm64`). The standalone client runs without Nix. The tested macOS baseline is 15.8.2. Older releases remain unqualified. There is no Intel Mac client.

[Install with Nix](https://github.com/peerunlock/peerunlock-nixos#install-the-client) using the tag matching your server, or follow the standalone instructions below.

## Download the standalone client

Choose the [release matching your server](README.md#matching-releases). Download its `peerunlock-<tag>-aarch64-darwin.zip` and `SHA256SUMS`. Put both in a new directory in your home folder where you want to keep the client. Open Terminal in that directory. [PeerUnlock releases](https://github.com/peerunlock/peerunlock/releases)

## Verify and extract

If your server uses a different release, replace `v0.1.3` with its tag,
including the leading `v`. Check the exact filename with the macOS SHA-256
utility.

```sh
archive="peerunlock-v0.1.3-aarch64-darwin.zip"
entry=$(awk -v name="$archive" 'NF == 2 && $2 == name' SHA256SUMS) &&
  test -n "$entry" &&
  printf '%s\n' "$entry" | shasum -a 256 -c -
```

Continue only if the exact ZIP name is followed by `OK`. A missing entry
fails the check without printing a result. The checksum establishes
agreement with the manifest. Publisher identity depends on how you obtained
and authenticated that manifest.

```sh
unzip "$archive" peerunlock LICENSES.txt
./peerunlock --version
```

If the shell reports `permission denied` because the executable bit was lost in extraction or transfer, run `chmod u+x ./peerunlock` and try the version command again. Keep `LICENSES.txt` alongside the executable.

## If macOS blocks the first run

The client has an ad hoc signature with no Developer ID team identity. Notarization is deferred. If macOS reports an unidentified developer or says it cannot check the file, confirm that you trust the release source and that the checksum matched. After trying to launch this binary, open **System Settings → Privacy & Security**. Find the blocked PeerUnlock item, choose **Open Anyway**, and confirm the prompt for this executable. If macOS reports malware or damage, stop and check the download and its source. [Apple's instructions for opening downloaded software](https://support.apple.com/en-us/102445)

## Make the client available in Terminal

Run `./peerunlock --version` and expect `peerunlock` followed by the selected version without its leading `v`. To use the remaining guides as written, expose the verified executable on your PATH. For a fresh installation, run these commands in its permanent directory.

```sh
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/peerunlock" "$HOME/.local/bin/peerunlock"
export PATH="$HOME/.local/bin:$PATH"
peerunlock --version
```

Keep the bin directory on PATH in future sessions. You can also stay in this directory and use `./peerunlock` wherever the guides say `peerunlock`. Follow [your first remote unlock](QUICKSTART.md) to create the Mac's identity, pair with the verified server and enter the passphrase at the interactive prompt.
