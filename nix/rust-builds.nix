{ pkgs, craneSrc, buildIdentity ? "unknown" }:
let
  host = pkgs.stdenv.hostPlatform;
  targetPkgs = if host.isLinux && !host.isStatic then pkgs.pkgsStatic else pkgs;
  inherit (targetPkgs) lib stdenv buildPackages;
  crane = import craneSrc { pkgs = targetPkgs; };
  platform = stdenv.hostPlatform;
  # All locked external crates come from crates.io. Crane can use the existing
  # Nixpkgs vendor directory directly as its immutable directory source.
  vendor = targetPkgs.pkgsBuildBuild.rustPlatform.importCargoLock { lockFile = ../Cargo.lock; };
  # The same Cargo audit wrapper and target compiler/linker settings as the
  # Nixpkgs release hook. The wrapper falls back to Cargo where unsupported.
  cargo = "${targetPkgs.rust.envVars.setEnv} ${buildPackages.cargo-auditable-cargo-wrapper}/bin/cargo";
  flags = "--frozen --verbose --target ${platform.rust.rustcTargetSpec}";
  workspace = "--workspace" + lib.optionalString (!platform.isLinux) " --exclude peerunlockd";
  release = "${cargo} build ${flags} --release --bins -p peerunlock"
    + lib.optionalString platform.isLinux " -p peerunlockd";
  test = "${cargo} test ${flags} ${workspace}";
  clippyCommand = "${cargo} clippy ${flags} ${workspace} --all-targets -- -D warnings";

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
    env = { CARGO_PROFILE_RELEASE_STRIP = "false"; } # stdenv strips the installed binaries
      // lib.optionalAttrs platform.isDarwin { NIX_NO_SELF_RPATH = "1"; };
    buildPhaseCargoCommand = release;
  };
  releaseDeps = crane.buildDepsOnly releaseArgs;
  devArgs = common // { nativeBuildInputs = [ buildPackages.clippy ]; };
  devDeps = crane.buildDepsOnly (devArgs // {
    pname = "peerunlock-workspace";
    buildPhaseCargoCommand = ''
      ${test} --no-run
      ${clippyCommand}
    '';
  });

  production = crane.mkCargoDerivation (releaseArgs // {
    env = releaseArgs.env // { PEERUNLOCK_BUILD_ID = buildIdentity; };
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
      # Check the linked native providers while local symbol names are available.
      # Cargo-auditable can also record webpki's inactive optional Ring edge.
      for exe in "$out/bin/peerunlock" "$daemon/bin/peerunlockd"; do
        ${targetPkgs.pkgsBuildBuild.binutils}/bin/nm --defined-only --format=posix "$exe" > native-symbols
        if ! grep -q '^aws_lc_[0-9]' native-symbols; then
          echo "Missing native AWS-LC definitions in $exe" >&2
          exit 1
        fi
        if grep -q '^ring_core_' native-symbols; then
          echo "Unexpected native Ring definitions in $exe" >&2
          exit 1
        fi
      done
      # Crane's post-install hooks process $out automatically.
      removeReferencesToRustToolchain "$daemon"
      removeReferencesToVendoredSources "$daemon"
    '' + lib.optionalString platform.isDarwin ''
      ${buildPackages.llvmPackages.llvm}/bin/llvm-nm --defined-only --format=posix "$out/bin/peerunlock" > native-symbols
      ${buildPackages.python3}/bin/python3 ${../tools/inspect-darwin.py} symbols native-symbols
    '';
    # Inspect the installed files after stdenv stripping, using build-machine tools.
    postFixup = lib.optionalString platform.isLinux ''
      PATH=${lib.makeBinPath (with targetPkgs.pkgsBuildBuild; [ file binutils rust-audit-info jq ])}:$PATH \
        bash ${../tools/inspect-linux-linking.sh} ${platform.parsed.cpu.name} \
          "$out/bin/peerunlock" "$daemon/bin/peerunlockd"
    '';
    __structuredAttrs = true;
    disallowedRequisites = [
      releaseDeps vendor craneSrc
      buildPackages.cargo buildPackages.cargo-auditable-cargo-wrapper
      buildPackages.rustc buildPackages.rustc-unwrapped
    ];
    outputChecks = lib.optionalAttrs platform.isLinux {
      out.allowedReferences = [ "out" ];
      daemon.allowedReferences = [ "daemon" ];
    } // lib.optionalAttrs platform.isDarwin { out.allowedReferences = []; };
    meta.license = with lib.licenses; [ mit asl20 ];
  } // lib.optionalAttrs platform.isDarwin {
    # The Nixpkgs SDK propagates its build of Apple's libiconv. Use the
    # matching macOS install name in the standalone CLI before final signing.
    postFixup = ''
      ${buildPackages.llvmPackages.llvm}/bin/llvm-install-name-tool \
        -change "${lib.getLib targetPkgs.libiconv}/lib/libiconv.2.dylib" /usr/lib/libiconv.2.dylib \
        "$out/bin/peerunlock"
    '';
    # Stripping and the reference-removal hooks can change signed bytes.
    # Finalize the ad-hoc signature and inspect the installed file after fixup.
    doInstallCheck = true;
    installCheckPhase = ''
      runHook preInstallCheck
      exe="$out/bin/peerunlock"
      source ${buildPackages.darwin.signingUtils}
      sign "$exe"
      export PATH=${lib.makeBinPath (with buildPackages; [ llvmPackages.llvm rust-audit-info ])}:$PATH
      ${buildPackages.python3}/bin/python3 ${../tools/inspect-darwin.py} final "$exe"
      "$exe" --version
      runHook postInstallCheck
    '';
  });
in {
  inherit production;
  workspaceTests = crane.mkCargoDerivation (devArgs // {
    pname = "peerunlock-workspace-tests";
    cargoArtifacts = devDeps;
    env.PEERUNLOCK_TEST_CLI = "${production.out}/bin/peerunlock";
    __darwinAllowLocalNetworking = platform.isDarwin;
    doCheck = true;
    buildPhaseCargoCommand = "";
    checkPhaseCargoCommand = test;
  } // lib.optionalAttrs platform.isDarwin {
    preCheck = ''
      ${buildPackages.python3}/bin/python3 ${./tests/darwin-inspection.py} ${../tools/inspect-darwin.py}
    '';
  });
  clippy = crane.mkCargoDerivation (devArgs // {
    pname = "peerunlock-clippy";
    cargoArtifacts = devDeps;
    buildPhaseCargoCommand = clippyCommand;
  });
}
