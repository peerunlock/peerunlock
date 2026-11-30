{ pkgs, self, nixpkgs }:
let
  resources = pkgs.writeText "lab-resources.json" (builtins.toJSON {
    enrollment = ./enrollment.nix;
    guest = ./guest.nix;
    rules = ./relay.nft;
    peerunlockRevision = self.rev or (self.dirtyRev or null);
    peerunlockSource = self.outPath;
    nixpkgsRevision = nixpkgs.rev or null;
    nixpkgsSource = nixpkgs.outPath;
    inherit (pkgs.OVMF) firmware variables;
  });
in pkgs.writeShellApplication {
  name = "lab";
  runtimeInputs = with pkgs; [ nix qemu_kvm socat ];
  text = ''
    exec ${pkgs.python3}/bin/python3 -I ${./lab.py} ${resources} "$@"
  '';
}
