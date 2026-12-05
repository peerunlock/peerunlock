{ pkgs, system, reviewOutput ? false }:
let
  inherit (pkgs) lib;
  linux = pkgs.stdenv.hostPlatform.isLinux;
  targetPkgs = if linux then pkgs.pkgsStatic else pkgs;
  vendor = targetPkgs.pkgsBuildBuild.rustPlatform.importCargoLock { lockFile = ../../Cargo.lock; };
  project = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../Cargo.toml ../../Cargo.lock ../../crates ../../flake.lock ../rust-builds.nix
      ../../LICENSE-MIT ../../LICENSE-APACHE
      (lib.fileset.maybeMissing ../../.cargo/config.toml)
      (lib.fileset.maybeMissing ../../.cargo/config)
    ];
  };
  sources = builtins.fromJSON (builtins.readFile ./sources.json);
  extra = pkgs.linkFarm "peerunlock-license-inputs" (lib.mapAttrsToList (name: spec: {
    inherit name;
    path = pkgs.fetchurl { inherit name; inherit (spec) url sha256; };
  }) sources);
in
pkgs.runCommand "peerunlock-${system}-LICENSES.txt" {
  nativeBuildInputs = [ pkgs.cargo pkgs.rustc pkgs.python3 ]
    ++ lib.optionals linux [ pkgs.gnutar pkgs.gzip ];
} ''
  cd ${project}
  export CARGO_HOME="$TMPDIR/cargo"
  tree() {
    cargo --config 'source.crates-io.replace-with="vendored-sources"' \
      --config 'source.vendored-sources.directory="${vendor}"' \
      tree --frozen -e "$1" --target ${targetPkgs.stdenv.hostPlatform.rust.rustcTargetSpec} \
      -p peerunlock ${lib.optionalString linux "-p peerunlockd"} --prefix none --format '{p}'
  }
  tree normal > "$TMPDIR/tree"
  tree normal,no-proc-macro > "$TMPDIR/target-tree"
  ${lib.optionalString linux ''
    mkdir "$TMPDIR/musl"
    tar -xzf ${targetPkgs.stdenv.cc.libc.src} -C "$TMPDIR/musl" --strip-components=1
  ''}
  python3 ${./generate.py} --catalog ${./.} --project ${project} --system ${system} \
    --tree "$TMPDIR/tree" --target-tree "$TMPDIR/target-tree" \
    --std ${pkgs.rustPlatform.rustLibSrc} --vendor ${vendor} \
    --extra ${extra} ${lib.optionalString linux ''--musl "$TMPDIR/musl"''} \
    ${lib.optionalString reviewOutput "--review-output"} --output "$out"
''
