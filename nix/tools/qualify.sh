# Bash body for writeShellApplication.
set -euo pipefail
export LC_ALL=C

vm_checks=(connectivity unlock unlock-cache encrypted-boot initrd-recovery-reserve)
checks=(peerunlock peerunlockd qualify formatting clippy workspace-tests initrd-module "${vm_checks[@]}")
arch=$(uname -m)
if [[ $arch == x86_64 ]]; then checks+=(lab-installer); fi

usage() {
  cat <<'HELP'
Usage (from the PeerUnlock checkout):
  qualify list
  qualify run BASELINE|REV [--confirm-release]
  qualify check NAME BASELINE|REV [--confirm-release]
  qualify log NAME REV
  qualify measure BASELINE|REV [--confirm-release]
  qualify --help

Baselines: locked-unstable, release-26.11, stable-26.11, current-unstable.
REV is a full 40-character lowercase hexadecimal Nixpkgs commit.
For stable-26.11, verify the official NixOS release announcement first,
then pass --confirm-release. The numbered channel can carry beta artifacts.
run executes the complete native Linux flake check, including both packages.
log prints an existing build log for the selected check and exact revision.
measure runs fresh installed boots and prints a private evidence directory.
Use a disk-backed TMPDIR with space for the disposable VM disks.
HELP
  printf '\nAvailable Linux checks\n'
  printf '  %s\n' "${checks[@]}"
}

bad_args() {
  printf 'qualify: %s\nTry qualify --help for usage.\n' "$*" >&2
  exit 2
}

fail() {
  printf 'qualify: %s\n' "$*" >&2
  exit 1
}

is_revision() { [[ $1 =~ ^[0-9a-f]{40}$ ]]; }

contains_check() {
  local requested=$1 name
  shift
  for name in "$@"; do
    [[ $name == "$requested" ]] && return 0
  done
  return 1
}

mode=${1:-}
check=
case "$mode" in
  -h|--help)
    [[ $# == 1 ]] || bad_args "unexpected arguments after $mode"
    usage
    exit 0 ;;
  list)
    [[ $# == 1 ]] || bad_args "unexpected arguments after $mode"
    printf '%s\n' "${checks[@]}"
    exit 0 ;;
  run|measure) shift ;;
  check|log)
    shift
    check=${1:-}
    contains_check "$check" "${checks[@]}" || bad_args "expected a named check, got '$check'"
    shift ;;
  *) bad_args "expected list, run, check, log or measure, got '$mode'" ;;
esac

selection=${1:-}
[[ -n $selection ]] || bad_args "select a baseline or a full Nixpkgs revision"
shift
if [[ $mode == log ]] && ! is_revision "$selection"; then
  bad_args "log requires the exact Nixpkgs revision from the qualification run"
fi
baseline=$selection
case "$selection" in
  stable-26.11)
    [[ $# == 1 && ${1:-} == --confirm-release ]] ||
      bad_args "verify the official NixOS 26.11 release, then use stable-26.11 --confirm-release"
    shift ;;
  locked-unstable|release-26.11|current-unstable) ;;
  *)
    is_revision "$selection" || bad_args "unknown baseline or invalid full revision '$selection'"
    baseline=explicit ;;
esac
[[ $# == 0 ]] || bad_args "unexpected argument '$1'"

# Nix packages this script in the store. Select the source and lock at runtime.
root=$(git rev-parse --show-toplevel) || fail "run from a PeerUnlock Git checkout"
cd -- "$root"
[[ -f flake.nix && -f flake.lock && -f crates/cli/Cargo.toml && -f crates/daemon/Cargo.toml ]] ||
  fail "expected the PeerUnlock root flake in $root"
head=$(git rev-parse --verify HEAD)
state=$(git status --porcelain=v1 --untracked-files=normal)
kernel=$(uname -s)
case "$kernel/$arch" in
  Linux/x86_64|Linux/aarch64) system="$arch-linux" ;;
  *) fail "use a native x86_64-linux or aarch64-linux builder (found $kernel/$arch)" ;;
esac
printf 'Checkout: %s\nPeerUnlock revision: %s\n' "$root" "$head" >&2
if [[ -n $state ]]; then
  printf 'Working tree: dirty\n%s\n' "$state" >&2
  patch_digest=$(git diff --no-ext-diff --no-textconv --binary HEAD -- | sha256sum)
  printf 'Tracked patch SHA-256: %s\n' "${patch_digest%% *}" >&2
else
  printf 'Working tree: clean\n' >&2
fi
printf 'Builder architecture: %s\nBaseline: %s\n' "$system" "$baseline" >&2

case "$baseline" in
  locked-unstable)
    rev=$(jq -er '.nodes as $n | $n[$n[.root].inputs.nixpkgs].locked.rev' flake.lock) ||
      fail "could not read the locked Nixpkgs revision in $root/flake.lock" ;;
  release-26.11)
    metadata=$(nix flake metadata --no-write-lock-file --refresh --json github:NixOS/nixpkgs/release-26.11)
    rev=$(jq -er .revision <<< "$metadata") || fail "no Nixpkgs revision in release-26.11 metadata" ;;
  current-unstable)
    rev=$(curl -fsSL https://channels.nixos.org/nixos-unstable/git-revision) ;;
  stable-26.11)
    # Capture body and final URL from the same request, even during a channel update.
    response=$(curl -fsSL -w '\n%{url_effective}' https://channels.nixos.org/nixos-26.11/git-revision)
    url=${response##*$'\n'}
    artifact='^https://releases\.nixos\.org/nixos/26\.11/nixos-26\.11\.[0-9]+(\.[0-9a-f]+)?/git-revision$'
    [[ $url =~ $artifact ]] || fail "unexpected stable release artifact: $url"
    rev=${response%$'\n'*}
    rev=${rev%$'\n'}
    printf 'Release artifact: %s\n' "$url" >&2 ;;
  explicit) rev=$selection ;;
esac
is_revision "$rev" || fail "$baseline did not resolve to a full lowercase Nixpkgs commit"
printf 'Nixpkgs revision: %s\n' "$rev" >&2
input=(--no-write-lock-file --override-input nixpkgs "github:NixOS/nixpkgs/$rev")

step() {
  local label=$1 status
  shift
  printf 'Starting %s\n' "$label"
  if "$@"; then
    printf 'Passed: %s\n' "$label"
  else
    status=$?
    printf 'Failed: %s (exit %d); stopping here.\n' "$label" "$status" >&2
    exit "$status"
  fi
}

if [[ $mode == log ]]; then
  exec nix log "${input[@]}" ".#checks.$system.$check"
fi

# Keep the reported builder local, and ensure flake check selects our native system.
config=$(nix config show --json)
configured_system=$(jq -er '.system.value' <<< "$config")
[[ $configured_system == "$system" ]] || fail "Nix system $configured_system must match native $system"
eval_system=$(jq -r '."eval-system".value // ""' <<< "$config")
[[ -z $eval_system || $eval_system == "$system" ]] || fail "Nix eval-system $eval_system must match native $system"
if [[ $mode == run || $mode == measure ]] || contains_check "$check" "${vm_checks[@]}"; then
  [[ $(stat -Lc %F /dev/kvm) == 'character special file' ]] ||
    fail "provide /dev/kvm and grant the Nix build user access"
  jq -e '."system-features".value | (index("kvm") != null and index("nixos-test") != null)' \
    <<< "$config" >/dev/null || fail "enable the kvm and nixos-test Nix system features"
fi
if [[ $mode == measure ]]; then
  # The driver normally reuses fixed vm-state-* names in XDG_RUNTIME_DIR.
  # Each run owns its scratch disks and a separate metadata-only output.
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/pu-vm.XXXXXXXX")
  trap 'rm -rf -- "$scratch"' EXIT
  evidence=$(mktemp -d "${TMPDIR:-/tmp}/peerunlock-evidence.XXXXXXXX")
  printf 'Measurement evidence: %s\n' "$evidence"
  printf 'PeerUnlock %s\nNixpkgs %s\nBuilder %s\n' "$head" "$rev" "$system" > "$evidence/checkout"
  if [[ -n $state ]]; then
    printf 'dirty\nTracked patch SHA-256: %s\n' "${patch_digest%% *}"
  else
    echo clean
  fi >> "$evidence/checkout"
  XDG_RUNTIME_DIR="$scratch" TMPDIR="$scratch" step 'fresh initrd measurements' \
    nix run "${input[@]}" --builders '' -L .#initrd-measurements -- -o "$evidence"
elif [[ $mode == check ]]; then
  step "check $check" nix build "${input[@]}" --builders '' --no-link -L ".#checks.$system.$check"
else
  step 'flake check' nix flake check "${input[@]}" --builders '' -L .
fi
