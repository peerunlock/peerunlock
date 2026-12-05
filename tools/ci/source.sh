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
  [[ $GITHUB_REF_NAME =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)\.[0-9]+)?$ ]]
  [[ $GITHUB_REF == "refs/tags/$GITHUB_REF_NAME" ]]
  [[ $(git rev-parse --verify "$GITHUB_REF^{commit}") == "$GITHUB_SHA" ]]
  if [[ ${GITHUB_EVENT_NAME:-} == push ]]; then
    jq -e '.created == true and .forced == false and .deleted == false' "$GITHUB_EVENT_PATH" >/dev/null ||
      { echo "Expected creation of a new version tag" >&2; exit 1; }
  fi
  identifier=$GITHUB_REF_NAME
else
  identifier=$(git rev-parse --short=12 HEAD)
fi
echo "IDENTIFIER=$identifier" >> "$GITHUB_ENV"
