{ pkgs, packages, nixpkgs, self }:

let
  inherit (pkgs) lib;
  system = pkgs.stdenv.hostPlatform.system;
  args = {
    inherit system;
    module = self.nixosModules.default;
    nixpkgs = nixpkgs.outPath;
    daemon = packages.peerunlockd;
  };
  # Warm the installer store with the inputs of the few derivations that
  # change on enrollment. No build closure is installed on the encrypted root.
  templateFor = identityFile: (import ./encrypted-system.nix (args // {
    inherit identityFile;
    peers.placeholder = lib.concatStrings (lib.replicate 64 "0");
  })).config;
  template = templateFor "/etc/peerunlock/identity";
  prior = (templateFor "/etc/peerunlock/previous").system.build.toplevel;
  units = template.boot.initrd.systemd.contents."/etc/systemd/system".source;
  build = template.system.build;
  # The enrollment flake contains only its configuration and two public IDs.
  # Both inputs point at already available sources, including nixpkgs for the
  # PeerUnlock flake itself. No registry or external substituter is needed.
  enrollmentFlake = pkgs.writeText "qualification-flake.nix" ''
    {
      inputs.nixpkgs.url = "path:${nixpkgs.outPath}";
      inputs.peerunlock.url = "path:${self.outPath}";
      inputs.peerunlock.inputs.nixpkgs.follows = "nixpkgs";
      outputs = { self, nixpkgs, peerunlock }:
        let installed = identityFile: (import ./installed.nix {
          inherit identityFile;
          nixpkgs = nixpkgs.outPath;
          module = peerunlock.nixosModules.default;
          daemon = peerunlock.packages.${system}.peerunlockd;
          system = "${system}";
          peers = builtins.fromJSON (builtins.readFile ./peers.json);
        }).system;
        in {
          packages.${system}.default = installed "/etc/peerunlock/identity";
          packages.${system}.prior = installed "/etc/peerunlock/previous";
        };
    }
  '';
  disk = { diskImage = "./installed.qcow2"; diskSize = 8192; useDefaultFilesystems = false; };
  python = pkgs.python3.withPackages (p: [ p.pexpect ]);
in pkgs.testers.runNixOSTest {
  name = "peerunlock-encrypted-boot";
  defaults.virtualisation.restrictNetwork = true;
  nodes.client = {
    virtualisation.memorySize = 768;
    environment.systemPackages = [ packages.peerunlock ];
  };
  nodes.installer = {
    nix.enable = true;
    nix.settings.substituters = lib.mkForce [];
    virtualisation = disk // {
      memorySize = 4096;
      cores = 2;
      useEFIBoot = true;
      directBoot.enable = true;
      writableStoreUseTmpfs = false;
      emptyDiskImages = [ 4096 ];
      fileSystems."/" = { device = "/dev/vdb"; fsType = "ext4"; autoFormat = true; };
      additionalPaths = [
        self.outPath nixpkgs.outPath enrollmentFlake
        build.toplevel build.toplevel.inputDerivation prior prior.inputDerivation units.inputDerivation
        # The compressed image discards references to its input files.
        (pkgs.writeText "initrd-inputs" build.initialRamdisk.contentsJSON)
        pkgs.makeInitrdNGTool pkgs.cpio pkgs.gzip pkgs.stdenvNoCC
      ];
    };
    environment.systemPackages = [
      pkgs.nixos-install pkgs.nixos-enter packages.peerunlockd pkgs.parted
      pkgs.dosfstools pkgs.cryptsetup pkgs.e2fsprogs pkgs.util-linux pkgs.cpio
    ];
  };
  # Only the launcher is used. The guest OS and its entire store come from
  # nixos-install on the shared disk, like the pinned NixOS installer test.
  nodes.server.virtualisation = disk // {
    # QEMU runs in server.state_dir. Only this named guest port writes the
    # event file; the driver retains its own virtconsole for its shell.
    qemu.options = [
      "-chardev file,id=events,path=peerunlock-events"
      "-device virtio-serial-pci,id=fixturebus"
      "-device virtserialport,bus=fixturebus.0,chardev=events,name=org.peerunlock.events"
    ];
    useBootLoader = true;
    useEFIBoot = true;
    directBoot.enable = false;
    installBootLoader = false;
    efi.keepVariables = false;
    mountHostNixStore = false;
    memorySize = 2048;
    cores = 2;
    fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
  };

  testScript = { nodes }:
    assert nodes.server.networking.primaryIPAddress == "192.168.1.3";
    ''
      enrollment_flake = "${enrollmentFlake}"
      installed_config = "${./encrypted-system.nix}"
      install_helper = "${pkgs.python3}/bin/python ${./encrypted-guest.py}"
      provision_test = "${pkgs.python3}/bin/python ${./installed-provisioning.py}"
      archive_reader = "${../modules/check-initrd-contents.py}"
      boot_installer = "${build.installBootLoader}"
      client_helper = "${python}/bin/python ${./unlock-fixture.py}"
      verifier_source = "${./encrypted-guest.py}"
      ${builtins.readFile ./encrypted-boot.py}
    '';
}
