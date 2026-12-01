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
            inherit pkgs nixpkgs self;
            packages = self.packages.${system};
            measure = true;
          }).driver;
          qualify = pkgs.writeShellApplication {
            name = "qualify";
            runtimeInputs = with pkgs; [ coreutils curl gitMinimal jq nix ];
            text = builtins.readFile ./nix/tools/qualify.sh;
          };
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          lab = import ./nix/lab/package.nix { inherit pkgs self nixpkgs; };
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
          qualify =
            let
              media = relayOnly: import ./nix/lab/media.nix {
                inherit nixpkgs;
                peerunlock = self;
                settings = {
                  inherit relayOnly;
                  measureResources = relayOnly;
                  peers.client = pkgs.lib.concatStrings (pkgs.lib.replicate 64 "1");
                  rootUuid = "655cf0ae-6e83-4bfc-9c03-99e6b5757342";
                  swapUuid = "cf87a58b-2959-412f-8a27-593f7a1ecafc";
                  diskGiB = 24;
                };
              };
            in
            assert system != "x86_64-linux" || pkgs.lib.all
              (relayOnly: builtins.isString (media relayOnly).drvPath) [ false true ];
            pkgs.runCommand "peerunlock-qualification-tests" {
              nativeBuildInputs = with pkgs; [ bash coreutils gitMinimal jq python3 ];
              QUALIFY_SCRIPT = ./nix/tools/qualify.sh;
              EXPORTED_CHECKS = pkgs.lib.concatStringsSep "\n" (builtins.attrNames self.checks.${system});
              LAB_SOURCE = ./nix/lab;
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
              ${pkgs.lib.optionalString (system == "x86_64-linux") ''
                test -e ${(media false).installerEnvironment}
                ${packages.lab}/bin/lab --help
              ''}
              python3 ${./nix/tests/lab.py}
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
          initrd-recovery-reserve = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs self;
            reserve = true;
          };
          unlock-cache = import ./nix/tests/unlock.nix { inherit pkgs packages; reuse = true; };
        });
    };
}
