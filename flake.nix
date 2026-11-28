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
            packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer pkg-config ];
          };
        });
      packages = forAll (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          mkPackage = name: pkgs.rustPlatform.buildRustPackage {
            pname = name;
            version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
            src = pkgs.lib.cleanSource self;
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "-p" name ];
            cargoTestFlags = [ "-p" name ];
            meta.license = with pkgs.lib.licenses; [ mit asl20 ];
          };
        in
        {
          default = self.packages.${system}.peerunlock;
          peerunlock = mkPackage "peerunlock";
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          peerunlockd = mkPackage "peerunlockd";
        });
    };
}
