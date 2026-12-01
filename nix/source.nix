lib:
let
  source = extra: lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions ([ ../Cargo.toml ../Cargo.lock ../crates ] ++ extra);
  };
in {
  rust = source [];
  # Public inputs for reevaluating an enrolled system with its packaged daemon.
  # Each installer supplies the configuration and helpers it actually imports.
  system = files: source ([
    ./source.nix ./package.nix
    ./modules/peerunlock.nix ./modules/append-identity.py ./modules/check-initrd-contents.py
  ] ++ files);
}
