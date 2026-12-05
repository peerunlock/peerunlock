{ pkgs, nixpkgs, craneSrc, buildIdentity, lab }:
let
  # Exercise the same immutable source the packaged launcher uses for enrollment.
  media = relayOnly: import "${lab.enrollmentSource}/nix/lab/media.nix" {
    inherit nixpkgs craneSrc;
    settings = {
      inherit relayOnly buildIdentity;
      measureResources = relayOnly;
      peers.client = pkgs.lib.concatStrings (pkgs.lib.replicate 64 "1");
      rootUuid = "655cf0ae-6e83-4bfc-9c03-99e6b5757342";
      swapUuid = "cf87a58b-2959-412f-8a27-593f7a1ecafc";
      diskGiB = 24;
    };
  };
  ordinary = media false;
in
assert builtins.isString ordinary.drvPath && builtins.isString (media true).drvPath;
pkgs.runCommand "peerunlock-lab-installer-check" {
  inherit (ordinary) installerEnvironment;
} ''
  test -e "$installerEnvironment"
  ${lab}/bin/lab --help
  touch "$out"
''
