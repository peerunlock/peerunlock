{
  description = "Optional llm agents for PeerUnlock development";

  inputs = {
    project.url = "path:../..";

    nixpkgs.follows = "project/nixpkgs";

    llm-agents.url = "github:numtide/llm-agents.nix";

    jailed-agents = {
      url = "github:andersonjoseph/jailed-agents";
      inputs.llm-agents.follows = "llm-agents";
    };
  };

  outputs = { nixpkgs, project, jailed-agents, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
    in
    {
      packages = nixpkgs.lib.genAttrs systems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};

          projectTools =
            project.devShells.${system}.default.nativeBuildInputs;

          jailedCodex =
            jailed-agents.lib.${system}.makeJailedCodex {
              extraPkgs = projectTools ++ [ pkgs.stdenv.cc pkgs.python3 ];

              fwdEnv = [ "CARGO_HOME" ];

              extraReadwriteDirs = [ "~/Sources/peerunlock-android" ];
            };
        in
        {
          default = jailedCodex;
          jailed-codex = jailedCodex;
        });
    };

  nixConfig = {
    extra-substituters = [ "https://cache.numtide.com" ];
    extra-trusted-public-keys = [ "niks3.numtide.com-1:DTx8wZduET09hRmMtKdQDxNNthLQETkc/yaX7M4qK0g=" ];
  };
}
