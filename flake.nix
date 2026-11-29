{
  description = "PeerUnlock development environment and packages";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      linuxSystems = [ "x86_64-linux" "aarch64-linux" ];
      systems = linuxSystems ++ [ "x86_64-darwin" "aarch64-darwin" ];
      forAll = nixpkgs.lib.genAttrs systems;
    in
    {
      nixosModules.default = import ./nix/modules/peerunlock.nix;
      devShells = forAll (system:
        let pkgs = nixpkgs.legacyPackages.${system}; in {
          default = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer pkg-config cargo-audit ];
          };
        });
      packages = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          mkPackage = name: pkgs.callPackage ./nix/package.nix { inherit name; };
        in
        {
          default = self.packages.${system}.peerunlock;
          peerunlock = mkPackage "peerunlock";
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd = mkPackage "peerunlockd";
          qualify = pkgs.writeShellApplication {
            name = "qualify";
            runtimeInputs = with pkgs; [ coreutils curl gitMinimal jq nix ];
            text = builtins.readFile ./nix/tools/qualify.sh;
          };
        });
      apps = nixpkgs.lib.genAttrs linuxSystems (system: {
        qualify = {
          type = "app";
          program = "${self.packages.${system}.qualify}/bin/qualify";
        };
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
          qualify = pkgs.runCommand "peerunlock-qualification-tests" {
            nativeBuildInputs = with pkgs; [ bash coreutils gitMinimal jq python3 ];
            QUALIFY_SCRIPT = ./nix/tools/qualify.sh;
          } ''
            ${packages.qualify}/bin/qualify --help
            python3 ${./nix/tests/qualify.py}
            touch "$out"
          '';
          initrd-module = import ./nix/tests/initrd-module.nix {
            inherit pkgs nixpkgs;
            module = self.nixosModules.default;
          };
          connectivity = import ./nix/tests/connectivity.nix { inherit pkgs packages; };
          unlock = import ./nix/tests/unlock.nix { inherit pkgs packages; };
          encrypted-boot = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs;
            inherit self;
          };
          unlock-cache = import ./nix/tests/unlock.nix { inherit pkgs packages; reuse = true; };
        });
    };
}
