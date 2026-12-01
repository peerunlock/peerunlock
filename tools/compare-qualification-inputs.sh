#!/usr/bin/env bash
# Evaluation and old logs only. Run on the maintainer's native Linux Nix host.
set -euo pipefail
receipts=$(realpath -e -- "${1:?usage: bash tools/compare-qualification-inputs.sh EVIDENCE_DIR [OLD_COMMIT]}")
prior=${2:-4028e905c705de7c454b2f2c83051c7156e80333}
system=$(uname -m)-linux
repo=$(git rev-parse --show-toplevel)
head=$(git -C "$repo" rev-parse HEAD)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
git -C "$repo" diff --no-ext-diff --no-textconv --binary HEAD -- > "$receipts/checkout.patch"
git -C "$repo" status --short --branch > "$receipts/status"
printf '%s\n' "$head" > "$receipts/commit"
git clone --quiet --no-hardlinks --no-checkout "$repo" "$scratch/probe"
cd "$scratch/probe"

snapshot() {
  nix eval --no-write-lock-file --option allow-import-from-derivation false --json ".#checks.$system" \
    --apply 'xs: builtins.mapAttrs (_: c: c.drvPath) xs // (if xs ? lab-installer then {
      lab-environment = xs.lab-installer.installerEnvironment.drvPath;
    } else {})' | jq -S . > "$receipts/$1.json"
}

if git checkout --quiet --detach "$prior" && snapshot before; then
  git rev-parse HEAD > "$receipts/before-commit"
  while IFS=$'\t' read -r name drv; do
    nix log "$drv" > "$receipts/before-$name.log" 2> "$receipts/before-$name.stderr" ||
      printf 'Log unavailable for %s (%s)\n' "$name" "$drv" >&2
  done < <(jq -r 'to_entries[] | [.key,.value] | @tsv' "$receipts/before.json")
else
  printf 'Old derivations unavailable at %s. Continuing with the current checkout.\n' "$prior" >&2
fi

git checkout --quiet --detach "$head"
if [[ -s $receipts/checkout.patch ]]; then
  git apply --intent-to-add "$receipts/checkout.patch"
fi
snapshot base
probe() {
  local label=$1 file=$2 edit=$3
  cp -- "$file" "$scratch/original"
  sed "$edit" "$scratch/original" > "$file"
  if cmp -s "$file" "$scratch/original"; then
    echo "Probe did not change $file" >&2
    exit 1
  fi
  snapshot "$label"
  cp -- "$scratch/original" "$file"
}
probe docs README.md '$aDocumentation probe.'
probe rust crates/cli/src/main.rs 's/Print the existing public ID/Display the existing public ID/'
probe module nix/modules/peerunlock.nix 's/"PeerUnlock initrd password agent"/"PeerUnlock initrd password agent (probe)"/'
probe fixture nix/tests/restart-fixture.sh 's/^phase=setup$/phase=probe-setup/'

printf 'check\tdocs\trust\tmodule\tfixture\n'
jq -rs '.[0] as $base | ($base | keys[]) as $k |
  [$k, (.[1:][] | if .[$k] == $base[$k] then "=" else "changed" end)] | @tsv' \
  "$receipts"/{base,docs,rust,module,fixture}.json
