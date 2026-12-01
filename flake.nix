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
          initrd-measurements = (import ./nix/tests/encrypted-boot.nix {
            inherit pkgs nixpkgs;
            packages = self.packages.${system};
            measurementCheckout = {
              peerunlock = self.rev or (self.dirtyRev or "unknown");
              source = self.outPath;
            };
          }).driver;
          qualify = pkgs.writeShellApplication {
            name = "qualify";
            runtimeInputs = with pkgs; [ coreutils curl gitMinimal jq nix ];
            text = builtins.readFile ./nix/tools/qualify.sh;
          };
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          lab = import ./nix/lab/package.nix {
            inherit pkgs nixpkgs;
            peerunlockRevision = self.rev or (self.dirtyRev or null);
          };
        });
      apps = nixpkgs.lib.genAttrs linuxSystems (system: {
        qualify = {
          type = "app";
          program = "${self.packages.${system}.qualify}/bin/qualify";
        };
      } // nixpkgs.lib.optionalAttrs (system == "x86_64-linux") {
        lab = {
          type = "app";
          program = "${self.packages.${system}.lab}/bin/lab";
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
          workspaceTests = pkgs.rustPlatform.buildRustPackage {
            pname = "peerunlock-workspace-tests";
            inherit (packages.peerunlock) version src cargoDeps;
            __darwinAllowLocalNetworking = pkgs.stdenv.hostPlatform.isDarwin;
            doCheck = true;
            checkType = "test";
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
          };
        in
        {
          # Refer to the package outputs so qualification reuses their builds.
          peerunlock = packages.peerunlock;
          workspace-tests = assert workspaceTests.doCheck; workspaceTests;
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
          peerunlockd =
            assert packages.peerunlock.drvPath == packages.peerunlockd.drvPath;
            assert packages.peerunlock.outPath != packages.peerunlockd.outPath;
            packages.peerunlockd;
          qualify = pkgs.runCommand "peerunlock-qualification-tests" {
            nativeBuildInputs = with pkgs; [ bash coreutils gitMinimal jq python3 ];
            QUALIFY_SCRIPT = ./nix/tools/qualify.sh;
            EXPORTED_CHECKS = pkgs.lib.concatStringsSep "\n" (builtins.attrNames self.checks.${system});
            LAB_SOURCE = pkgs.lib.fileset.toSource {
              root = ./nix/lab;
              fileset = pkgs.lib.fileset.unions [ ./nix/lab/lab.py ./nix/lab/install.py ];
            };
            OBSERVER = ./nix/tests/resource-observer.sh;
            PUBLISHER_QUEUE = ./nix/tests/publisher-queue.sh;
            FIXTURE_SS = "${pkgs.iproute2}/bin/ss";
            SUMMARY = ./nix/tests/resource-summary.py;
            ENCRYPTED_GUEST = ./nix/tests/encrypted-guest.py;
          } ''
            ${packages.qualify}/bin/qualify --help
            ${packages.qualify}/bin/qualify list | LC_ALL=C sort > listed-checks
            diff -u <(printf '%s\n' "$EXPORTED_CHECKS") listed-checks
            python3 ${./nix/tests/qualify.py}
            python3 ${./nix/tests/resource-evidence.py}
            python3 ${./nix/tests/lab.py}
            touch "$out"
          '';
          initrd-module = import ./nix/tests/initrd-module.nix {
            inherit pkgs nixpkgs;
            inherit (packages) peerunlockd;
            module = self.nixosModules.default;
          };
          connectivity = import ./nix/tests/connectivity.nix { inherit pkgs packages; };
          unlock = import ./nix/tests/unlock.nix { inherit pkgs packages; };
          encrypted-boot = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs;
          };
          initrd-recovery-reserve = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs;
            reserve = true;
          };
          unlock-cache = import ./nix/tests/unlock.nix { inherit pkgs packages; reuse = true; };
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          lab-installer = import ./nix/tests/lab-installer.nix {
            inherit pkgs nixpkgs;
            inherit (packages) lab;
          };
        });
    };
}
