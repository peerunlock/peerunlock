{ pkgs, packages, nixpkgs, craneSrc, buildIdentity, measurementCheckout ? null, reserve ? false }:
let
  inherit (pkgs) lib;
  system = pkgs.stdenv.hostPlatform.system;
  measure = measurementCheckout != null;
  source = (import ../source.nix lib).system ([
    ./encrypted-system.nix ./service-stop-evidence.sh ./resource-observer.sh
  ] ++ (if measure then [ ./resource-observer.nix ] else [
    ./containment-fixture.nix ./console-failure.sh ./publisher-queue.sh ./reserve-sample.sh ./restart-fixture.sh
  ]));
  # Warm the installer store with the inputs of the few derivations that
  # change on enrollment. No build closure is installed on the encrypted root.
  templateFor = identityFile: (import "${source}/nix/tests/encrypted-system.nix" {
    inherit nixpkgs craneSrc system measure identityFile buildIdentity;
    peers.placeholder = lib.concatStrings (lib.replicate 64 "0");
  }).config;
  template = templateFor "/etc/peerunlock/identity";
  build = template.system.build;
  warm = cfg: [
    cfg.system.build.toplevel cfg.system.build.toplevel.inputDerivation
    cfg.boot.initrd.systemd.contents."/etc/systemd/system".source.inputDerivation
    # The compressed image discards references to its input files.
    (pkgs.writeText "initrd-inputs" cfg.system.build.initialRamdisk.contentsJSON)
  ];
  # The guest evaluates the same expression and immutable inputs as templateFor.
  # Only the public peers and the selected generation vary during enrollment.
  enrollmentFlake = pkgs.writeText "qualification-flake.nix" ''
    {
      inputs.nixpkgs.url = "path:${nixpkgs.outPath}";
      inputs.crane = { url = "path:${craneSrc}"; flake = false; };
      inputs.peerunlock = { url = "path:${source}"; flake = false; };
      outputs = { self, nixpkgs, crane, peerunlock }:
        let installed = identityFile: (import (peerunlock.outPath + "/nix/tests/encrypted-system.nix") {
          inherit identityFile nixpkgs;
          buildIdentity = ${builtins.toJSON buildIdentity};
          craneSrc = crane.outPath;
          measure = ${lib.boolToString measure};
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
in
assert !(measure && reserve);
assert template.boot.initrd.services.peerunlock.package.outPath == packages.peerunlockd.outPath;
pkgs.testers.runNixOSTest {
  name = if measure then "peerunlock-initrd-measurements"
    else if reserve then "peerunlock-initrd-recovery-reserve" else "peerunlock-encrypted-boot";
  qemu.forceAccel = true;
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
        source.outPath nixpkgs.outPath craneSrc enrollmentFlake
        pkgs.makeInitrdNGTool pkgs.cpio pkgs.gzip pkgs.stdenvNoCC
      ] ++ warm template ++ lib.optionals (!measure && !reserve) (warm (templateFor "/etc/peerunlock/previous"));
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
    ] ++ lib.optionals (!measure) [
      "-chardev socket,id=gate,path=fixture-gate,server=on,wait=off"
      "-device virtserialport,bus=fixturebus.0,chardev=gate,name=org.peerunlock.gate"
      "-chardev file,id=starts,path=fixture-starts"
      "-device virtserialport,bus=fixturebus.0,chardev=starts,name=org.peerunlock.starts"
    ];
    useBootLoader = true;
    useEFIBoot = true;
    directBoot.enable = false;
    installBootLoader = false;
    efi.keepVariables = false;
    mountHostNixStore = false;
    memorySize = if reserve then 4096 else 2048;
    cores = 2;
    fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
  };

  testScript = { nodes }:
    assert nodes.server.networking.primaryIPAddress == "192.168.1.3";
    ''
      enrollment_flake = "${enrollmentFlake}"
      measure = ${if measure then "True" else "False"}
      reserve = ${if reserve then "True" else "False"}
      installed_source = "${source}"
      daemon_package = "${packages.peerunlockd}"
      measurement_checkout: dict[str, str] = ${builtins.toJSON (if measure then measurementCheckout else {})}
      nixpkgs_revision = "${nixpkgs.rev or "unknown"}"
      cargo_lock_sha256 = "${builtins.hashFile "sha256" ../../Cargo.lock}"
      resource_summary = "${./resource-summary.py}"
      install_helper = "${pkgs.python3}/bin/python ${./encrypted-guest.py}"
      provision_test = "${pkgs.python3}/bin/python ${./installed-provisioning.py}"
      archive_reader = "${../modules/check-initrd-contents.py}"
      boot_installer = "${build.installBootLoader}"
      client_helper = "${python}/bin/python ${./unlock-fixture.py}"
      verifier_source = "${./encrypted-guest.py}"
      ${builtins.readFile ./encrypted-boot.py}
      ${lib.optionalString (!measure) (builtins.readFile ./restart-boot.py)}
      power_off(client)
      print(f"Installed machine test elapsed {time.monotonic() - started:.3f}s")
    '';
}
