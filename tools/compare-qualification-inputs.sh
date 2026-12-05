#!/usr/bin/env bash
# Run on the maintainer's native Linux Nix host. Builds are opt-in.
set -euo pipefail
receipts=$(realpath -e -- "${1:?usage: bash tools/compare-qualification-inputs.sh EVIDENCE_DIR [OLD_COMMIT [--measure-rust]]}")
prior=${2:-4028e905c705de7c454b2f2c83051c7156e80333}
measure=${3:-}
if [[ -n $measure && $measure != --measure-rust ]]; then
  echo "Unknown option: $measure" >&2
  exit 2
fi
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
  local artifacts=""
  if [[ -n $measure ]]; then
    artifacts=' // (if xs.peerunlock ? cargoArtifacts then {
      release-deps = xs.peerunlock.cargoArtifacts.drvPath;
      workspace-deps = xs.workspace-tests.cargoArtifacts.drvPath;
      clippy-deps = xs.clippy.cargoArtifacts.drvPath;
    } else {})'
  fi
  nix eval --no-write-lock-file --option allow-import-from-derivation false --json ".#checks.$system" \
    --apply 'xs: builtins.mapAttrs (_: c: c.drvPath) xs // (if xs ? lab-installer then {
      lab-environment = xs.lab-installer.installerEnvironment.drvPath;
    } else {})'"$artifacts" | jq -S . > "$receipts/$1.json"
}

# Use store paths for inventory so missing historical packages never trigger builds.
runtime_sizes() {
  local label=$1 name path
  for name in peerunlock peerunlockd; do
    path=$(nix eval --raw --no-write-lock-file ".#$name.outPath")
    if [[ -x $path/bin/$name ]]; then
      stat -Lc '%s %n' "$path/bin/$name" > "$receipts/$label-$name.bytes"
      nix path-info --json --closure-size "$path" > "$receipts/$label-$name.size.json"
      nix path-info -r "$path" > "$receipts/$label-$name.closure"
    else
      echo "Missing $path ($label). Runtime size unavailable." >&2
    fi
  done
}

if git checkout --quiet --detach "$prior" && snapshot before; then
  if [[ -n $measure ]]; then
    runtime_sizes before
  fi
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
# Capture live build vs substitution events as well as Cargo's original log.
timed_build() {
  local label=$1 attr=.#checks.$system.$2
  echo "Measuring $label" >&2
  local started=$SECONDS
  nix build -L --log-format internal-json --no-write-lock-file --out-link "$receipts/$label" "$attr" 2>&1 |
    awk '{print systime(), $0; fflush()}' > "$receipts/$label.activity"
  echo "$((SECONDS - started))" > "$receipts/$label.seconds"
  # Cargo can retain terminal colors in Nix logs, even with redirected stdout.
  nix log --no-write-lock-file "$attr" | sed -E 's/\x1b\[[0-9;]*m//g' > "$receipts/$label.log"
}

measure_apps() {
  local label=$1 expected=$2
  timed_build "$label-cli" peerunlock
  # Select the sibling output of the already built release derivation.
  nix build --no-write-lock-file --out-link "$receipts/$label-daemon" .#peerunlockd
  "$receipts/$label-cli/bin/peerunlock" --help > "$receipts/$label-help"
  if ! grep -Fq -- "$expected" "$receipts/$label-help"; then
    echo "Missing compiled help text in $receipts/$label-help" >&2
    exit 1
  fi
  timed_build "$label-tests" workspace-tests
  timed_build "$label-clippy" clippy
  runtime_sizes "$label"
}

# A clean-to-dirty transition now changes both embedded versions. Keep that
# transition out of the comparisons that measure changes to source files alone.
if [[ -n $measure && -z $(git status --porcelain) ]]; then
  echo "Using a documentation-only dirty baseline for the source probes." >&2
  printf '\n' >> README.md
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
probe docs README.md "\$aDocumentation probe."
rust_file=crates/cli/src/main.rs
rust_edit='s/Print the existing public ID/Display the existing public ID/'
probe rust "$rust_file" "$rust_edit"
probe module nix/modules/peerunlock.nix 's/"PeerUnlock initrd password agent"/"PeerUnlock initrd password agent (probe)"/'
probe fixture nix/tests/restart-fixture.sh 's/^phase=setup$/phase=probe-setup/'

snapshots=(base docs rust module fixture)
if [[ -n $measure ]]; then
  probe feature Cargo.toml 's/"error-context"/"error-context", "string"/'
  probe lock Cargo.lock "\$a# Lockfile input probe."
  snapshots+=(feature lock)
fi
printf 'check'
printf '\t%s' "${snapshots[@]:1}"
printf '\n'
files=()
for label in "${snapshots[@]}"; do
  files+=("$receipts/$label.json")
done
jq -rs '.[0] as $base | ($base | keys[]) as $k |
  [$k, (.[1:][] | if .[$k] == $base[$k] then "=" else "changed" end)] | @tsv' \
  "${files[@]}"

[[ -n $measure ]] || exit 0
# Check the cheap path predictions before compiling anything. The x86 lab
# launcher can change with the checkout revision even for a documentation edit.
jq -es 'map(del(."lab-installer")) | .[0] == .[1]' "$receipts"/{base,docs}.json >/dev/null
jq -es '.[0] as $b | .[1] as $r |
  all("release-deps","workspace-deps","clippy-deps"; $b[.] == $r[.]) and
  all("peerunlock","peerunlockd","workspace-tests","clippy"; $b[.] != $r[.])' \
  "$receipts"/{base,rust}.json >/dev/null
jq -e '."workspace-deps" == ."clippy-deps" and ."release-deps" != ."workspace-deps"' "$receipts/base.json" >/dev/null
timed_build release-deps peerunlock.cargoArtifacts
timed_build workspace-deps workspace-tests.cargoArtifacts
nix path-info --json --closure-size "$receipts/release-deps" "$receipts/workspace-deps" > "$receipts/artifacts.size.json"
measure_apps base 'Print the existing public ID'
sed -i "$rust_edit" "$rust_file"
measure_apps rust 'Display the existing public ID'
if cmp -s "$receipts"/{base,rust}-cli/bin/peerunlock; then
  echo "Compiled CLI did not change" >&2
  exit 1
fi

for consumer in cli tests clippy; do
  log=$receipts/rust-$consumer.log
  for crate in iroh iroh-relay noq noq-proto tokio tokio-macros aws-lc-rs aws-lc-sys rustls; do
    if ! grep -Eq "Fresh $crate v" "$log" || grep -Eq "(Compiling|Checking|Dirty) $crate v" "$log"; then
      echo "Incomplete reuse of $crate in $log" >&2
      exit 1
    fi
  done
  if ! grep -Eq '(Compiling|Checking) peerunlock v' "$log"; then
    echo "Missing first-party compiler activity in $log" >&2
    exit 1
  fi
done
