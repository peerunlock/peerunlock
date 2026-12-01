# Copied beside a public settings.json at creation. The launcher supplies
# the inputs by immutable store path. There is no registry/channel fallback.
{
  inputs.nixpkgs.url = "path:./nixpkgs";
  inputs.crane = { url = "path:./crane"; flake = false; };
  inputs.peerunlock = { url = "path:./peerunlock"; flake = false; };
  outputs = { self, nixpkgs, crane, peerunlock }: {
    packages.x86_64-linux.default = import (peerunlock.outPath + "/nix/lab/media.nix") {
      inherit nixpkgs;
      craneSrc = crane.outPath;
      settings = builtins.fromJSON (builtins.readFile ./settings.json);
    };
  };
}
