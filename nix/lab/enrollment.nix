# Copied beside a public settings.json at creation. The launcher supplies
# both inputs by immutable store path. There is no registry/channel fallback.
{
  inputs.nixpkgs.url = "path:./nixpkgs";
  inputs.peerunlock = { url = "path:./peerunlock"; flake = false; };
  outputs = { self, nixpkgs, peerunlock }: {
    packages.x86_64-linux.default = import (peerunlock.outPath + "/nix/lab/media.nix") {
      inherit nixpkgs;
      settings = builtins.fromJSON (builtins.readFile ./settings.json);
    };
  };
}
