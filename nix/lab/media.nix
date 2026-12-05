{ nixpkgs, craneSrc, settings }:
let
  system = "x86_64-linux";
  daemon = nixpkgs.legacyPackages.${system}.callPackage ../package.nix {
    inherit craneSrc;
    inherit (settings) buildIdentity;
    name = "peerunlockd";
  };
  installed = nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [
      ../modules/peerunlock.nix
      (import ./guest.nix { inherit settings daemon; })
    ];
  };
  target = installed.config.system.build.toplevel;
  installerEnvironment = installer.pkgs.runCommand "peerunlock-lab-installer-environment" {
    servicePath = installer.config.systemd.services.lab-install.environment.PATH;
    installerNix = installer.config.nix.package.out;
    targetNix = installed.config.nix.package.out;
    targetFindmnt = "${installed.pkgs.util-linuxMinimal}/bin/findmnt";
    targetPython = "${installed.pkgs.python3}/bin/python3";
    targetSystem = target;
    targetClosure = installer.pkgs.closureInfo { rootPaths = [ target ]; };
    bootInstaller = installed.config.system.build.installBootLoader;
  } ''
    ${installer.pkgs.python3}/bin/python3 -I ${../tests/lab-environment.py}
    touch "$out"
  '';
  installer = nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [ ({ config, lib, pkgs, modulesPath, ... }: {
      imports = [ (modulesPath + "/installer/cd-dvd/installation-cd-minimal.nix") ];
      isoImage.storeContents = [ target ];
      system.checks = [ installerEnvironment ];
      system.installer.channel.enable = false;
      nix.settings.substituters = lib.mkForce [];
      boot.loader.timeout = lib.mkForce 1;
      boot.kernelParams = lib.mkAfter [ "console=ttyS0,115200" "systemd.show_status=error" ];
      # Only the install service reads the serial tty. QEMU gives this ISO no NIC.
      systemd.services."serial-getty@ttyS0".enable = false;
      systemd.services.console-getty.enable = false;
      systemd.services.lab-install = {
        wantedBy = [ "multi-user.target" ];
        after = [ "register-nix-paths.service" "systemd-udev-trigger.service" ];
        unitConfig = {
          OnFailure = "poweroff.target";
          SuccessAction = "poweroff";
        };
        # nixos-install --system calls nix-env through its caller's PATH.
        # nixos-enter inherits coreutils and util-linux across the chroot.
        path = with pkgs; [
          config.nix.package.out coreutils cryptsetup dosfstools e2fsprogs nixos-install nixos-enter
          parted config.systemd.package util-linux
          daemon
        ];
        serviceConfig = {
          Type = "oneshot";
          ExecStart = "${pkgs.python3}/bin/python3 -I ${./install.py} ${target} ${pkgs.writeText "lab-settings.json" (builtins.toJSON settings)}";
          StandardInput = "tty-force";
          StandardOutput = "inherit";
          StandardError = "inherit";
          TTYPath = "/dev/ttyS0";
          TTYReset = true;
          UMask = "0077";
          LimitCORE = 0;
        };
      };
    }) ];
  };
in installer.config.system.build.isoImage // { inherit installerEnvironment; }
