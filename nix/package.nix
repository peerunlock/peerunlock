{
  pkgs,
  name,
  buildIdentity ? "unknown",
  # Standalone module/package imports use the root lock without evaluating a flake.
  craneSrc ?
    let
      lock = builtins.fromJSON (builtins.readFile ../flake.lock);
      craneNode = lock.nodes.${lock.root}.inputs.crane;
      pin = lock.nodes.${craneNode}.locked;
    in builtins.fetchTarball {
      name = "source";
      url = "https://github.com/${pin.owner}/${pin.repo}/archive/${pin.rev}.tar.gz";
      sha256 = pin.narHash;
    }
}:
let
  package = (import ./rust-builds.nix { inherit pkgs craneSrc buildIdentity; }).production;
  output = if name == "peerunlock" then package.out else package.daemon;
in
assert name == "peerunlock" || (pkgs.stdenv.hostPlatform.isLinux && name == "peerunlockd");
# Give each output its public executable name without changing the shared drv.
output // {
  pname = name;
  name = "${name}-${package.version}";
  meta = output.meta // { mainProgram = name; };
}
