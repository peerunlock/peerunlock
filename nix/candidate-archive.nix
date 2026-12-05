{ pkgs, packages, system, revision }:
let
  inherit (packages) peerunlock;
  linux = pkgs.stdenv.hostPlatform.isLinux;
  licenses = import ./licenses { inherit pkgs system; };
  extension = if linux then "tar.gz" else "zip";
  buildInfo = {
    inherit revision system;
    inherit (peerunlock) version;
    locks = {
      "Cargo.lock" = builtins.hashFile "sha256" ../Cargo.lock;
      "flake.lock" = builtins.hashFile "sha256" ../flake.lock;
    };
    outputs = { peerunlock = peerunlock.outPath; }
      // pkgs.lib.optionalAttrs linux { peerunlockd = packages.peerunlockd.outPath; };
  };
in
pkgs.runCommand "peerunlock-candidate-${peerunlock.version}-${system}" {
  nativeBuildInputs = with pkgs; [ coreutils python3 rust-audit-info ];
} ''
  set -o pipefail
  mkdir -p "$out/dist" "$out/evidence/audit"
  cd "$out/evidence"
  cat > build.json <<'JSON'
  ${builtins.toJSON buildInfo}
  JSON
  sha256sum build.json > hashes
  collect() {
    local bin="$1/bin/$2" archive="$2.${extension}"
    python3 ${./tools/candidate-archive.py} "$bin" "$out/dist/$archive" \
      ${licenses}
    rust-audit-info "$bin" > "audit/$2.json"
    (cd "$1/bin" && sha256sum "$2") >> hashes
    (cd "$out/dist" && sha256sum "$archive") >> hashes
    sha256sum "audit/$2.json" >> hashes
    ${pkgs.lib.optionalString linux ''
      ${pkgs.binutils}/bin/readelf -W -h -l -d "$bin" > "$2-elf.txt"
    ''}
    ${pkgs.lib.optionalString (system == "aarch64-linux") ''
      ${pkgs.binutils}/bin/readelf -Ws "$bin" | awk '
        $7 != "UND" && $8 ~ /sha3_keccak4_f1600_alt2$/ { print; found = 1 }
        END { if (!found) print "No definition visible in the installed symbol table" }
      ' > "$2-arm-sha3.txt"
    ''}
  }
  collect ${peerunlock} peerunlock
  ${pkgs.lib.optionalString linux "collect ${packages.peerunlockd} peerunlockd"}
  ${pkgs.lib.optionalString (!linux) ''
    ${pkgs.llvmPackages.llvm}/bin/llvm-otool -l ${peerunlock}/bin/peerunlock > macho.txt
  ''}
''
