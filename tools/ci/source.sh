#!/usr/bin/env bash
set -euo pipefail
host="$(uname -s)/$(uname -m)/$RUNNER_ARCH"
case "$SYSTEM/$host" in
  x86_64-linux/Linux/x86_64/X64|aarch64-linux/Linux/aarch64/ARM64) ;;
  aarch64-darwin/Darwin/arm64/ARM64)
    [[ $(sysctl -in sysctl.proc_translated) != 1 ]]
    sw_vers
    ;;
  *) echo "Unexpected runner $host for $SYSTEM" >&2; exit 1 ;;
esac
[[ $(git rev-parse HEAD) == "$GITHUB_SHA" && -z $(git status --porcelain) ]]
if [[ $GITHUB_REF_TYPE == tag ]]; then
  [[ $(git rev-parse "$GITHUB_REF^{commit}") == "$GITHUB_SHA" ]]
  identifier=$GITHUB_REF_NAME
else
  identifier=$(git rev-parse --short=12 HEAD)
fi
echo "IDENTIFIER=$identifier" >> "$GITHUB_ENV"
