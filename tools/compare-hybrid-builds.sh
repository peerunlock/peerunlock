#!/usr/bin/env bash
# Optional native Linux measurements for the hybrid key-establishment review.
set -euo pipefail
export LC_ALL=C

candidate=$(git rev-parse --show-toplevel)
scratch=$(mktemp -d)
arch=$(uname -m)
summary="$scratch/initrd-comparison.txt"
fmt='%-22s %16s %16s %18s\n'
contributions=()
echo "Comparison directory: $scratch"
trap 'if (( $? != 0 )); then echo "Comparison stopped. Partial results: $scratch" >&2; fi' EXIT

git -C "$candidate" worktree add --detach "$scratch/ring" cb3aeae3745593d7599dd843b7ffd3a4b3fbfe2a
git -C "$candidate" diff --binary HEAD | sha256sum | tee "$scratch/candidate-diff.sha256"
printf "$fmt" 'Compressed initrd (B)' Enabled Disabled 'Incremental bytes' > "$summary"

for label in Ring Candidate; do
  tree="$candidate"
  if [[ $label == Ring ]]; then tree="$scratch/ring"; fi
  echo "Building $label"
  time nix build -L --no-link "$tree#peerunlock" "$tree#peerunlockd"
  cli=$(nix eval --raw "$tree#peerunlock.outPath")
  daemon=$(nix eval --raw "$tree#peerunlockd.outPath")
  bins=("$cli/bin/peerunlock" "$daemon/bin/peerunlockd")
  stat -Lc '%s %n' "${bins[@]}"
  sha256sum "${bins[@]}" | tee "$scratch/$label-binaries.sha256"
  nix shell --inputs-from "$tree" nixpkgs#file nixpkgs#binutils nixpkgs#rust-audit-info nixpkgs#jq \
    -c bash "$tree/tools/inspect-linux-linking.sh" "$arch" "${bins[@]}"
  for exe in "${bins[@]}"; do
    inventory="$scratch/$label-${exe##*/}.json"
    nix shell --inputs-from "$tree" nixpkgs#rust-audit-info -c rust-audit-info "$exe" > "$inventory"
    nix shell --inputs-from "$tree" nixpkgs#jq -c jq -r '
      .packages[] | select(.name | IN("iroh","noq","rustls","ring","aws-lc-rs","aws-lc-sys","aws-lc-fips-sys")) |
      [.name,.version,(.kind // "runtime")] | @tsv' "$inventory"
  done
  for out in "$cli" "$daemon"; do
    nix-store -q --references "$out"
    nix path-info --closure-size "$out"
  done
  image="$scratch/$label-initrd"
  nix build -L --out-link "$image" "$tree#checks.$arch-linux.initrd-module"
  enabled=$(cat "$image/enabled-initrd-bytes")
  disabled=$(cat "$image/disabled-initrd-bytes")
  if ! [[ $enabled =~ ^[0-9]+$ && $disabled =~ ^[0-9]+$ ]]; then
    echo "Invalid initrd byte counts for $label in $image" >&2
    exit 1
  fi
  added=$((10#$enabled - 10#$disabled))
  contributions+=("$added")
  printf "$fmt" "$label" "$enabled" "$disabled" "$added" >> "$summary"
done

printf "$fmt" 'Candidate minus Ring' '' '' "$((contributions[1] - contributions[0]))" >> "$summary"
cat "$summary"
echo "Saved table: $summary"
