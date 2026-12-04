{ pkgs, packages, system, revision }:
let
  inherit (packages) peerunlock;
  linux = pkgs.stdenv.hostPlatform.isLinux;
  suffix = system + pkgs.lib.optionalString linux "-musl";
  buildInfo = {
    inherit revision system;
    locks = {
      "Cargo.lock" = builtins.hashFile "sha256" ../Cargo.lock;
      "flake.lock" = builtins.hashFile "sha256" ../flake.lock;
    };
    outputs = { peerunlock = peerunlock.outPath; }
      // pkgs.lib.optionalAttrs linux { peerunlockd = packages.peerunlockd.outPath; };
  };
in
pkgs.runCommand "peerunlock-candidate-${peerunlock.version}-${suffix}" {
  nativeBuildInputs = with pkgs; [ coreutils gnutar gzip rust-audit-info ];
} ''
  set -o pipefail
  mkdir -p bin audit "$out"
  collect() {
    install -m755 "$1/bin/$2" "bin/$2"
    cmp "$1/bin/$2" "bin/$2"
    rust-audit-info "bin/$2" > "audit/$2.json"
  }
  collect ${peerunlock} peerunlock
  ${pkgs.lib.optionalString linux "collect ${packages.peerunlockd} peerunlockd"}

  cat > build.json <<'JSON'
  ${builtins.toJSON buildInfo}
  JSON
  sha256sum build.json bin/* audit/* > SHA256SUMS
  archive=peerunlock-${peerunlock.version}-${suffix}.tar.gz
  tar --sort=name --mtime=@1 --owner=0 --group=0 --numeric-owner \
    --mode='u=rwX,go=rX' -cf - SHA256SUMS audit bin build.json | gzip -n > "$out/$archive"
  (cd "$out" && sha256sum "$archive" > ARCHIVE.sha256)
  ${pkgs.lib.optionalString (!linux) ''
    ${pkgs.llvmPackages.llvm}/bin/llvm-otool -l ${peerunlock}/bin/peerunlock > "$out/macho.txt"
  ''}
''
