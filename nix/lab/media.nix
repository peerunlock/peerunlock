{ nixpkgs, peerunlock, settings }:
let
  system = "x86_64-linux";
  daemon = peerunlock.packages.${system}.peerunlockd;
  installed = nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [
      peerunlock.nixosModules.default
      (import ./guest.nix { inherit settings daemon; })
    ];
  };
  target = installed.config.system.build.toplevel;
  installer = nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [ ({ lib, pkgs, modulesPath, ... }: {
      imports = [ (modulesPath + "/installer/cd-dvd/installation-cd-minimal.nix") ];
      isoImage.storeContents = [ target ];
      system.installer.channel.enable = false;
      boot.loader.timeout = lib.mkForce 1;
      boot.kernelParams = lib.mkAfter [ "console=ttyS0,115200" ];
      # Only the install service reads the serial tty. QEMU gives this ISO no NIC.
      systemd.services."serial-getty@ttyS0".enable = false;
      systemd.services.lab-install = {
        wantedBy = [ "multi-user.target" ];
        after = [ "register-nix-paths.service" "systemd-udev-trigger.service" ];
        unitConfig = {
          OnFailure = "poweroff.target";
          SuccessAction = "poweroff";
        };
        path = with pkgs; [
          coreutils cryptsetup dosfstools e2fsprogs nixos-install parted systemd util-linux
          daemon
        ];
        serviceConfig = {
          Type = "oneshot";
          ExecStart = "${pkgs.python3}/bin/python3 -I ${./install.py} ${target} ${pkgs.writeText "lab-settings.json" (builtins.toJSON settings)}";
          StandardInput = "tty-force";
          StandardOutput = "tty";
          StandardError = "tty";
          TTYPath = "/dev/ttyS0";
          UMask = "0077";
          LimitCORE = 0;
        };
      };
    }) ];
  };
in installer.config.system.build.isoImage
