#!/usr/bin/env bash
set -euo pipefail

locked=(--no-update-lock-file --no-write-lock-file --builders '')
build_system=$(nix config show system)
eval_system=$(nix config show eval-system)
if [[ $build_system != "$SYSTEM" || ( -n $eval_system && $eval_system != "$SYSTEM" ) ]]; then
  echo "Expected $SYSTEM, found Nix system=$build_system eval-system=$eval_system" >&2
  exit 1
fi
nix --version

prefix=.#
if [[ $OFFICIAL_RELEASE == true ]]; then
  prefix+="lib.releaseFor.$GITHUB_SHA.\"$GITHUB_REF_NAME\"."
fi
checks=(peerunlock formatting clippy workspace-tests)
if [[ $SYSTEM == *-linux ]]; then
  checks+=(peerunlockd qualify)
  if [[ $CANDIDATE == true ]]; then
    checks+=(initrd-module)
    if [[ $SYSTEM == x86_64-linux ]]; then checks+=(lab-installer); fi
  fi
fi
targets=()
for check in "${checks[@]}"; do targets+=("${prefix}checks.$SYSTEM.$check"); done
printf 'Selected %s\n' "${targets[@]}"

# Sample available blocks on the store volume during builds, including failed jobs.
disk() { df -Pk /nix/store | awk 'END {print "store volume KiB used=" $3 " free=" $4}'; }
disk
if [[ $SYSTEM == *-linux ]]; then
  echo "CPUs: $(nproc)"
  grep -E '^(MemTotal|SwapTotal):' /proc/meminfo
else
  sysctl hw.ncpu hw.memsize
fi
(while sleep 60 >/dev/null 2>&1; do disk; done) &
monitor=$!
trap 'kill "$monitor" 2>/dev/null || true; disk; echo "Build step elapsed: ${SECONDS}s"' EXIT

receipt="$RUNNER_TEMP/evidence"
mkdir -p "$receipt"
nix build "${locked[@]}" --no-link -L --json "${targets[@]}" > "$receipt/check-outputs.json"
if [[ $SYSTEM == aarch64-darwin ]]; then
  cli=$(nix eval "${locked[@]}" --raw "${prefix}packages.$SYSTEM.peerunlock.outPath")/bin/peerunlock
  /usr/bin/codesign --verify --strict --verbose=2 "$cli"
  /usr/bin/codesign --display --verbose=4 "$cli" 2> "$receipt/signature.txt"
fi
if [[ $CANDIDATE != true ]]; then exit 0; fi

version=$(nix eval "${locked[@]}" --raw "${prefix}packages.$SYSTEM.peerunlock.version")
if [[ $GITHUB_REF_TYPE == tag ]]; then
  [[ $GITHUB_REF_NAME == "v$version" ]] ||
    { echo "Tag must equal v$version" >&2; exit 1; }
fi
nix build "${locked[@]}" --no-link -L --json "${prefix}packages.$SYSTEM.candidate-archive" > "$receipt/archive-output.json"
archive=$(jq -er '.[0].outputs.out' "$receipt/archive-output.json")
cp -R "$archive/evidence/"* "$receipt/"
mkdir -p "$RUNNER_TEMP/dist"
suffix=$SYSTEM
if [[ $SYSTEM == *-linux ]]; then suffix+=-musl; fi
for file in "$archive/dist/"*; do
  base=${file##*/}
  name=${base%%.*}
  filename="$name-$IDENTIFIER-$suffix.${base#*.}"
  cp "$file" "$RUNNER_TEMP/dist/$filename"
  echo "$name=$filename" >> "$GITHUB_OUTPUT"
done
if [[ $SYSTEM == x86_64-linux ]]; then
  nix build "${locked[@]}" --no-link -L --json ./mobile#default > "$receipt/mobile-output.json"
  mobile=$(jq -er '.[0].outputs.out' "$receipt/mobile-output.json")
  filename="peerunlock-mobile-$IDENTIFIER-android.tar.gz"
  cp "$mobile/peerunlock-mobile-android.tar.gz" "$RUNNER_TEMP/dist/$filename"
  (cd "$mobile" && sha256sum peerunlock-mobile-android.tar.gz) > "$receipt/mobile.sha256"
  echo "mobile=$filename" >> "$GITHUB_OUTPUT"
fi
echo "attempt=$GITHUB_RUN_ATTEMPT" >> "$GITHUB_OUTPUT"
{
  echo "source=$GITHUB_SHA"
  echo "ref=$GITHUB_REF"
  echo "identifier=$IDENTIFIER"
  echo "worktree=clean"
  echo "version=$version"
  echo "system=$SYSTEM"
  echo "runner=$(uname -sm) $RUNNER_ARCH"
  echo "image=${ImageOS:-unknown} ${ImageVersion:-unknown}"
  if [[ $SYSTEM == aarch64-darwin ]]; then sw_vers; else cat /etc/os-release; fi
  echo "run=$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID attempt=$GITHUB_RUN_ATTEMPT"
  echo "checks=${checks[*]}"
  echo "archive-output=$archive"
  nix --version
} > "$receipt/provenance.txt"
