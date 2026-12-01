{ lib, stdenv, rustPlatform, name }:

let
  linux = stdenv.hostPlatform.isLinux;
  package = rustPlatform.buildRustPackage (finalAttrs: {
    pname = "peerunlock";
    version = (fromTOML (builtins.readFile ../Cargo.toml)).workspace.package.version;
    src = (import ./source.nix lib).rust;
    cargoLock.lockFile = ../Cargo.lock;
    cargoBuildFlags = [ "--bins" "-p" "peerunlock" ] ++ lib.optionals linux [ "-p" "peerunlockd" ];
    doCheck = false;
    disallowedRequisites = [ finalAttrs.cargoDeps ];
    meta.license = with lib.licenses; [ mit asl20 ];
  } // lib.optionalAttrs linux {
    outputs = [ "out" "daemon" ];
    installPhase = ''
      runHook preInstall
      release=target/${stdenv.hostPlatform.rust.cargoShortTarget}/$cargoBuildType
      install -Dm755 "$release/peerunlock" "$out/bin/peerunlock"
      install -Dm755 "$release/peerunlockd" "$daemon/bin/peerunlockd"
      runHook postInstall
    '';
    __structuredAttrs = true;
    outputChecks.out.disallowedRequisites = [ "daemon" ];
    outputChecks.daemon.disallowedRequisites = [ "out" ];
  });
  output = if name == "peerunlock" then package.out else package.daemon;
in
assert name == "peerunlock" || (linux && name == "peerunlockd");
# mkDerivation exports meta.mainProgram into the build environment. Give each
# selected output its public package and executable names after creating the drv.
output // {
  pname = name;
  name = "${name}-${package.version}";
  meta = output.meta // { mainProgram = name; };
}
