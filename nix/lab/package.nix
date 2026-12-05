{ pkgs, nixpkgs, craneSrc, buildIdentity, peerunlockRevision }:
let
  enrollmentSource = (import ../source.nix pkgs.lib).system [
    ./media.nix ./guest.nix ./install.py ./relay.nft ../tests/lab-environment.py
    ../tests/resource-observer.nix ../tests/resource-observer.sh
    ../tests/service-stop-evidence.sh ../tests/resource-summary.py
  ];
  resources = pkgs.writeText "lab-resources.json" (builtins.toJSON {
    enrollment = ./enrollment.nix;
    guest = ./guest.nix;
    rules = ./relay.nft;
    inherit peerunlockRevision buildIdentity;
    peerunlockSource = "${enrollmentSource}";
    launcher = ./lab.py;
    nixpkgsRevision = nixpkgs.rev or null;
    craneSource = craneSrc;
    nixpkgsSource = nixpkgs.outPath;
    inherit (pkgs.OVMF) firmware variables;
  });
in pkgs.writeShellApplication {
  name = "lab";
  passthru = { inherit enrollmentSource; };
  runtimeInputs = with pkgs; [ nix qemu_kvm socat ];
  text = ''
    exec ${pkgs.python3}/bin/python3 -I ${./lab.py} ${resources} "$@"
  '';
}
