lib:
let
  source = extra: lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions ([
      ../Cargo.toml ../Cargo.lock ../crates
      (lib.fileset.maybeMissing ../.cargo/config.toml)
      (lib.fileset.maybeMissing ../.cargo/config)
    ] ++ extra);
  };
in {
  rust = source [];
  # Public inputs for reevaluating an enrolled system with its packaged daemon.
  # Each installer supplies the configuration and helpers it actually imports.
  system = files: source ([
    ../flake.lock ./source.nix ./package.nix ./rust-builds.nix ../tools/inspect-linux-linking.sh
    ./modules/peerunlock.nix ./modules/append-identity.py ./modules/check-initrd-contents.py
  ] ++ files);
}
