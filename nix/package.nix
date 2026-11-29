{ lib, stdenv, rustPlatform, name }:

rustPlatform.buildRustPackage {
  pname = name;
  version = (fromTOML (builtins.readFile ../Cargo.toml)).workspace.package.version;
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../crates ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [ "-p" name ];
  cargoTestFlags = [ "-p" name ];
  __darwinAllowLocalNetworking = stdenv.hostPlatform.isDarwin;
  meta.license = with lib.licenses; [ mit asl20 ];
}
