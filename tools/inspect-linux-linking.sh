#!/usr/bin/env bash
# Inspect installed ELF files. Nix enforces the runtime-reference allowlist on each output.
set -euo pipefail
export LC_ALL=C
if (( $# < 2 )); then
  echo "usage: inspect-linux-linking.sh ARCH EXECUTABLE..." >&2
  exit 2
fi
case "$1" in
  x86_64) machine="Advanced Micro Devices X86-64" ;;
  aarch64) machine="AArch64" ;;
  *) echo "Unsupported Linux target architecture: $1" >&2; exit 2 ;;
esac
shift

for exe in "$@"; do
  file "$exe"
  header=$(readelf -hW "$exe")
  segments=$(readelf -lW "$exe")
  dynamic=$(readelf -dW "$exe")
  printf '%s\n' "$header" "$segments" "$dynamic"
  if [[ ! -x $exe ]] || ! grep -Eq 'Class:[[:space:]]+ELF64$' <<< "$header" ||
     ! grep -Eq 'Type:[[:space:]]+(EXEC|DYN)[[:space:]]' <<< "$header"; then
    echo "Expected a 64-bit ELF executable: $exe" >&2
    exit 1
  fi
  if ! grep -Eq "Machine:[[:space:]]+$machine$" <<< "$header"; then
    echo "Unexpected ELF architecture for $exe (expected $machine)" >&2
    exit 1
  fi
  if grep -Eq '^[[:space:]]*INTERP[[:space:]]' <<< "$segments" || [[ $dynamic == *'(NEEDED)'* ]]; then
    echo "Unexpected ELF interpreter or shared-library dependency in $exe" >&2
    exit 1
  fi

  # readelf pads single-digit section indices inside the brackets.
  sections=$(readelf -SW "$exe" | sed -nE 's/^ *\[ *[0-9]+\] +(\.[^ ]+) .*/\1/p')
  [[ -n $sections ]] || { echo "Could not read sections of $exe" >&2; exit 1; }
  tables=$(grep -Ex '\.(symtab|strtab|dynsym|dynstr)' <<< "$sections" || true)
  printf 'Retained symbol and string tables:\n%s\n' "${tables:-none}"
  if grep -E '^\.(z?debug($|_)|gnu\.linkonce\.wi\.|gnu\.debuglto_\.)' <<< "$sections"; then
    echo "DWARF debug sections remain in $exe" >&2
    exit 1
  fi
  echo "DWARF debug sections: none"
  if ! rust-audit-info "$exe" | jq -ers '
    if length != 1 then error("expected one Cargo audit inventory") else .[0].packages end |
    map(select(.name | IN("aws-lc-rs","aws-lc-sys","aws-lc-fips-sys","ring"))) |
    map(select((.kind // "runtime") == "runtime") | .name) |
    if index("aws-lc-rs") != null and index("aws-lc-sys") != null and index("aws-lc-fips-sys") == null
    then "Cargo audit entries marked runtime: \(join(", "))"
    else error("unexpected runtime provider entries: \(join(", "))") end'; then
    echo "Cargo audit inventory check failed for $exe" >&2
    exit 1
  fi
done
