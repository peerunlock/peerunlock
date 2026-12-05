{
  description = "PeerUnlock development environment and packages";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.crane = { url = "github:ipetkov/crane"; flake = false; };

  outputs = { self, nixpkgs, crane }: let
    craneSrc = crane.outPath;
    linuxSystems = [ "x86_64-linux" "aarch64-linux" ];
    systems = linuxSystems ++ [ "aarch64-darwin" ];
    forAll = nixpkgs.lib.genAttrs systems;
    version = (fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
    revision = self.dirtyRev or (self.rev or "unknown");
    # The CI caller selects this view only after verifying the official annotated tag push.
    forBuild = buildIdentity: nixpkgs.lib.fix (project: {
      nixosModules.default = { ... }: {
        imports = [ ./nix/modules/peerunlock.nix ];
        _module.args.peerunlockBuildIdentity = buildIdentity;
      };
      devShells = forAll (system:
        let pkgs = nixpkgs.legacyPackages.${system}; in {
          default = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer pkg-config cargo-audit ];
          };
        });
      packages = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          mkPackage = name: pkgs.callPackage ./nix/package.nix { inherit name craneSrc buildIdentity; };
        in
        {
          release = pkgs.writeShellApplication {
            name = "release";
            runtimeInputs = with pkgs; [ gitMinimal openssh python3 ];
            text = ''exec python3 -B ${./tools/ci}/maintainer.py "$@"'';
          };
          qualify = pkgs.writeShellApplication {
            name = "qualify";
            runtimeInputs = with pkgs; [ coreutils curl gitMinimal jq nix ];
            runtimeEnv.QUALIFY_CHECKS = pkgs.lib.concatStringsSep " " (builtins.attrNames project.checks.${system});
            text = builtins.readFile ./nix/tools/qualify.sh;
          };
          candidate-archive = import ./nix/candidate-archive.nix {
            inherit pkgs system;
            inherit revision;
            packages = project.packages.${system};
          };
          default = project.packages.${system}.peerunlock;
          peerunlock = mkPackage "peerunlock";
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd = mkPackage "peerunlockd";
          initrd-measurements = (import ./nix/tests/encrypted-boot.nix {
            inherit pkgs nixpkgs craneSrc buildIdentity;
            packages = project.packages.${system};
            measurementCheckout = {
              peerunlock = self.rev or (self.dirtyRev or "unknown");
              source = self.outPath;
            };
          }).driver;
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          lab = import ./nix/lab/package.nix {
            inherit pkgs nixpkgs craneSrc buildIdentity;
            peerunlockRevision = self.rev or (self.dirtyRev or null);
          };
        });
      apps = forAll (system: {
        release = {
          type = "app";
          program = "${project.packages.${system}.release}/bin/release";
        };
        qualify = {
          type = "app";
          program = "${project.packages.${system}.qualify}/bin/qualify";
        };
      } // nixpkgs.lib.optionalAttrs (system == "x86_64-linux") {
        lab = {
          type = "app";
          program = "${project.packages.${system}.lab}/bin/lab";
        };
      });
      checks = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          packages = project.packages.${system};
          rust = import ./nix/rust-builds.nix { inherit pkgs craneSrc buildIdentity; };
        in
        {
          # Refer to the package outputs so qualification reuses their builds.
          peerunlock = packages.peerunlock;
          workspace-tests = assert rust.workspaceTests.doCheck; rust.workspaceTests;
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
          clippy = rust.clippy;
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd =
            assert packages.peerunlock.drvPath == packages.peerunlockd.drvPath;
            assert packages.peerunlock.outPath != packages.peerunlockd.outPath;
            packages.peerunlockd;
          qualify = pkgs.runCommand "peerunlock-qualification-tests" {
            nativeBuildInputs = with pkgs; [ bash cargo coreutils cpio gitMinimal gnutar gzip jq python3 rustc stdenv.cc unzip ];
            LICENSE_GENERATOR = ./nix/licenses/generate.py;
            ASSEMBLER = ./nix/tools/candidate-archive.py;
            VERSION_SCRIPT = ./crates/core/build.rs;
            CI_TOOLS = ./tools/ci;
            WORKFLOWS = ./.github/workflows;
            QUALIFY_SCRIPT = ./nix/tools/qualify.sh;
            EXPORTED_CHECKS = pkgs.lib.concatStringsSep "\n" (builtins.attrNames project.checks.${system});
            LAB_SOURCE = pkgs.lib.fileset.toSource {
              root = ./nix/lab;
              fileset = pkgs.lib.fileset.unions [ ./nix/lab/lab.py ./nix/lab/install.py ];
            };
            OBSERVER = ./nix/tests/resource-observer.sh;
            CONSOLE_FAILURE = ./nix/tests/console-failure.sh;
            PUBLISHER_QUEUE = ./nix/tests/publisher-queue.sh;
            FIXTURE_SS = "${pkgs.iproute2}/bin/ss";
            SUMMARY = ./nix/tests/resource-summary.py;
            ARCHIVE_READER = ./nix/modules/check-initrd-contents.py;
            SMOKE_GUEST = ./nix/tests/smoke-guest.py;
            ENCRYPTED_GUEST = ./nix/tests/encrypted-guest.py;
          } ''
            ${packages.release}/bin/release --help
            ${packages.qualify}/bin/qualify --help
            ${packages.qualify}/bin/qualify list | LC_ALL=C sort > listed-checks
            diff -u <(printf '%s\n' "$EXPORTED_CHECKS") listed-checks
            python3 ${./nix/tests/licenses.py}
            python3 ${./nix/tests/candidate.py}
            python3 -B ${./nix/tests/publication.py}
            python3 ${./nix/tests/qualify.py}
            python3 ${./nix/tests/resource-evidence.py}
            python3 ${./nix/tests/lab.py}
            touch "$out"
          '';
          initrd-module = import ./nix/tests/initrd-module.nix {
            inherit pkgs nixpkgs;
            inherit (packages) peerunlockd;
            module = project.nixosModules.default;
          };
          smoke = import ./nix/tests/smoke.nix {
            inherit pkgs packages;
            module = project.nixosModules.default;
          };
          connectivity = import ./nix/tests/connectivity.nix { inherit pkgs packages; };
          unlock = import ./nix/tests/unlock.nix { inherit pkgs packages; };
          encrypted-boot = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs craneSrc buildIdentity;
          };
          initrd-recovery-reserve = import ./nix/tests/encrypted-boot.nix {
            inherit pkgs packages nixpkgs craneSrc buildIdentity;
            reserve = true;
          };
          unlock-cache = import ./nix/tests/unlock.nix { inherit pkgs packages; reuse = true; };
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          lab-installer = import ./nix/tests/lab-installer.nix {
            inherit pkgs nixpkgs craneSrc buildIdentity;
            inherit (packages) lab;
          };
        });
    });
  in (forBuild revision) // {
    # Both keys must match the clean flake evaluated by the native builder.
    lib.releaseFor = nixpkgs.lib.optionalAttrs (self ? rev && !(self ? dirtyRev)) {
      ${self.rev}."v${version}" = forBuild "v${version}@${self.rev}";
    };
  };
}
