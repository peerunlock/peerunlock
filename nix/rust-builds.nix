{ pkgs, craneSrc }:
let
  inherit (pkgs) lib stdenv;
  crane = import craneSrc { inherit pkgs; };
  platform = stdenv.hostPlatform;
  # All locked external crates come from crates.io. Crane can use the existing
  # Nixpkgs vendor directory directly as its immutable directory source.
  vendor = pkgs.rustPlatform.importCargoLock { lockFile = ../Cargo.lock; };
  # The same Cargo audit wrapper and target compiler/linker settings as the
  # Nixpkgs release hook. The wrapper falls back to Cargo where unsupported.
  cargo = "${pkgs.rust.envVars.setEnv} ${pkgs.cargo-auditable-cargo-wrapper}/bin/cargo";
  flags = "--frozen --verbose --target ${platform.rust.rustcTargetSpec}";
  workspace = "--workspace" + lib.optionalString (!platform.isLinux) " --exclude peerunlockd";
  release = "${cargo} build ${flags} --release --bins -p peerunlock"
    + lib.optionalString platform.isLinux " -p peerunlockd";
  test = "${cargo} test ${flags} ${workspace}";
  clippy = "${cargo} clippy ${flags} ${workspace} --all-targets -- -D warnings";

  common = {
    pname = "peerunlock";
    version = (fromTOML (builtins.readFile ../Cargo.toml)).workspace.package.version;
    src = (import ./source.nix lib).rust;
    cargoVendorDir = vendor;
    strictDeps = true;
    doCheck = false;
    doInstallCargoArtifacts = false;
  };
  releaseArgs = common // {
    env.CARGO_PROFILE_RELEASE_STRIP = "false"; # stdenv strips the installed binaries
    buildPhaseCargoCommand = release;
  };
  releaseDeps = crane.buildDepsOnly releaseArgs;
  devArgs = common // { nativeBuildInputs = [ pkgs.clippy ]; };
  devDeps = crane.buildDepsOnly (devArgs // {
    pname = "peerunlock-workspace";
    buildPhaseCargoCommand = ''
      ${test} --no-run
      ${clippy}
    '';
  });
in {
  production = crane.mkCargoDerivation (releaseArgs // {
    cargoArtifacts = releaseDeps;
    outputs = [ "out" ] ++ lib.optional platform.isLinux "daemon";
    nativeBuildInputs = [
      crane.removeReferencesToRustToolchainHook
      crane.removeReferencesToVendoredSourcesHook
    ];
    installPhaseCommand = ''
      releaseDir=target/${platform.rust.cargoShortTarget}/release
      install -Dm755 "$releaseDir/peerunlock" "$out/bin/peerunlock"
    '' + lib.optionalString platform.isLinux ''
      install -Dm755 "$releaseDir/peerunlockd" "$daemon/bin/peerunlockd"
      # Crane's post-install hooks process $out automatically.
      removeReferencesToRustToolchain "$daemon"
      removeReferencesToVendoredSources "$daemon"
    '';
    __structuredAttrs = true;
    disallowedRequisites = [
      releaseDeps vendor craneSrc pkgs.cargo pkgs.cargo-auditable-cargo-wrapper pkgs.rustc pkgs.rustc-unwrapped
    ];
    outputChecks = lib.optionalAttrs platform.isLinux {
      out.disallowedRequisites = [ "daemon" ];
      daemon.disallowedRequisites = [ "out" ];
    };
    meta.license = with lib.licenses; [ mit asl20 ];
  });
  workspaceTests = crane.mkCargoDerivation (devArgs // {
    pname = "peerunlock-workspace-tests";
    cargoArtifacts = devDeps;
    __darwinAllowLocalNetworking = platform.isDarwin;
    doCheck = true;
    buildPhaseCargoCommand = "";
    checkPhaseCargoCommand = test;
  });
  clippy = crane.mkCargoDerivation (devArgs // {
    pname = "peerunlock-clippy";
    cargoArtifacts = devDeps;
    buildPhaseCargoCommand = clippy;
  });
}
