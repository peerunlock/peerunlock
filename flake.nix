{
  description = "PeerUnlock development environment and packages";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = nixpkgs.lib.genAttrs systems;
    in
    {
      devShells = forAll (system:
        let pkgs = nixpkgs.legacyPackages.${system}; in {
          default = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer pkg-config cargo-audit ];
          };
        });
      packages = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          mkPackage = name: pkgs.rustPlatform.buildRustPackage {
            pname = name;
            version = (fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
            src = pkgs.lib.cleanSource self;
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "-p" name ];
            cargoTestFlags = [ "-p" name ];
            # QUIC integration tests bind only to loopback.
            __darwinAllowLocalNetworking = pkgs.stdenv.hostPlatform.isDarwin;
            meta.license = with pkgs.lib.licenses; [ mit asl20 ];
          };
        in
        {
          default = self.packages.${system}.peerunlock;
          peerunlock = mkPackage "peerunlock";
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd = mkPackage "peerunlockd";
        });
      checks = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          packages = self.packages.${system};
          # Keep the daemon Linux-only, including in workspace checks.
          workspaceFlags = [ "--workspace" ]
            ++ pkgs.lib.optionals (!pkgs.stdenv.hostPlatform.isLinux) [
            "--exclude"
            "peerunlockd"
          ];
          workspaceTests = packages.peerunlock.overrideAttrs (_: {
            pname = "peerunlock-workspace-tests";
            cargoTestFlags = workspaceFlags;
            # cargo test builds its own targets; package checks cover binaries.
            buildPhase = ''
              runHook preBuild
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              mkdir -p "$out"
              runHook postInstall
            '';
          });
        in
        {
          # Refer to the package outputs so qualification reuses their builds.
          peerunlock = packages.peerunlock;
          workspace-tests = workspaceTests;
          formatting = pkgs.stdenvNoCC.mkDerivation {
            pname = "peerunlock-formatting";
            inherit (packages.peerunlock) version src;
            nativeBuildInputs = [ pkgs.cargo pkgs.rustfmt ];
            dontConfigure = true;
            buildPhase = ''
              runHook preBuild
              cargo fmt --all -- --check
              runHook postBuild
            '';
            installPhase = ''mkdir -p "$out"'';
          };
          clippy = workspaceTests.overrideAttrs (old: {
            pname = "peerunlock-clippy";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = ''
              runHook preBuild
              cargo clippy --frozen ${pkgs.lib.escapeShellArgs workspaceFlags} --all-targets -- -D warnings
              runHook postBuild
            '';
            doCheck = false;
          });
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd = packages.peerunlockd;
          connectivity = import ./nix/tests/connectivity.nix { inherit pkgs packages; };
          unlock = import ./nix/tests/unlock.nix { inherit pkgs packages; };
          unlock-cache = import ./nix/tests/unlock.nix { inherit pkgs packages; reuse = true; };
        });
    };
}
