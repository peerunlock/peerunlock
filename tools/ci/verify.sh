#!/usr/bin/env bash
set -euo pipefail
receipt="$RUNNER_TEMP/candidate"
if command -v nix >/dev/null; then echo "Expected a host without Nix" >&2; exit 1; fi
grep -Fx "source=$GITHUB_SHA" "$receipt/provenance.txt"
grep -Fx "system=$SYSTEM" "$receipt/provenance.txt"
checkout=$PWD
version=$(sed -n 's/^version=//p' "$receipt/provenance.txt")
suffix=$SYSTEM
names=(peerunlock)
if [[ $SYSTEM == *-linux ]]; then
  suffix+=-musl
  names+=(peerunlockd)
fi
cd "$receipt"
archive="peerunlock-$version-$suffix.tar.gz"
shasum -a 256 "$archive" | diff - ARCHIVE.sha256

dest=$(mktemp -d "$RUNNER_TEMP/extracted.XXXXXXXX")
tar -xzf "$archive" -C "$dest"
cd "$dest"
shasum -a 256 --check SHA256SUMS
jq -e --arg rev "$GITHUB_SHA" --arg system "$SYSTEM" '.revision == $rev and .system == $system' build.json
for lock in Cargo.lock flake.lock; do
  actual=$(shasum -a 256 "$checkout/$lock")
  [[ ${actual%% *} == "$(jq -er --arg lock "$lock" '.locks[$lock]' build.json)" ]]
done
mkdir empty-home
for name in "${names[@]}"; do
  output=$(jq -er --arg name "$name" '.outputs[$name]' build.json)
  [[ $output == /nix/store/* && ! -e $output && -x bin/$name && -s audit/$name.json ]]
  if [[ $SYSTEM == aarch64-darwin ]]; then /usr/bin/codesign --verify --strict --verbose=2 "bin/$name"; fi
  actual=$(env -i HOME="$PWD/empty-home" PATH=/usr/bin:/bin "bin/$name" --version)
  [[ $actual == "$name $version" ]]
done
env -i HOME="$PWD/empty-home" PATH=/usr/bin:/bin bin/peerunlock list
