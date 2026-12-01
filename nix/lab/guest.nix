{ settings, daemon }:
{ lib, pkgs, modulesPath, ... }:
let
  luks = uuid: {
    device = "/dev/disk/by-uuid/${uuid}";
    crypttabExtraOpts = [ "x-initrd.attach" "password-cache=yes" ];
  };
  nft = "${pkgs.nftables}/bin/nft";
  rules = "${./relay.nft}";
in {
  imports = [ (modulesPath + "/profiles/qemu-guest.nix") ]
    ++ lib.optional (settings.measureResources or false) ../tests/resource-observer.nix;
  system.stateVersion = "26.05";
  networking.hostName = "peerunlock-lab";
  documentation.enable = false;
  boot.loader.systemd-boot.enable = true;
  boot.loader.efi.canTouchEfiVariables = false;
  boot.kernelParams = lib.mkAfter [ "console=ttyS0,115200" ];
  boot.initrd = {
    kernelModules = [ "virtio_net" ] ++ lib.optional settings.relayOnly "nf_tables";
    services.resolved.enable = true;
    systemd.network = {
      enable = true;
      networks."10-lab" = {
        matchConfig.Driver = "virtio_net";
        networkConfig = {
          DHCP = "ipv4";
          IPv6AcceptRA = !settings.relayOnly;
        };
      };
    };
    luks.devices = {
      cryptroot = luks settings.rootUuid;
      cryptswap = luks settings.swapUuid;
    };
    services.peerunlock = {
      enable = true;
      package = daemon;
      authorizedPeers = settings.peers;
      target = "cryptroot";
      identityFile = "/etc/peerunlock/identity";
    };
    systemd.services = {
      "systemd-cryptsetup@cryptswap" = {
        overrideStrategy = "asDropin";
        after = [ "systemd-cryptsetup@cryptroot.service" ];
      };
      peerunlock = lib.mkIf settings.relayOnly {
        requires = [ "lab-relay-filter.service" ];
        after = [ "lab-relay-filter.service" ];
      };
      lab-relay-filter = lib.mkIf settings.relayOnly {
        unitConfig.DefaultDependencies = false;
        after = [ "systemd-modules-load.service" ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = [ "${nft} -f ${rules}" "${nft} list table inet lab_relay" ];
        };
      };
    };
    systemd.storePaths = lib.optionals settings.relayOnly [ pkgs.nftables rules ];
  };
  fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
  fileSystems."/boot" = {
    device = "/dev/disk/by-label/PUESP";
    fsType = "vfat";
    options = [ "uid=0" "gid=0" "fmask=0077" "dmask=0077" ];
  };
  swapDevices = [ { device = "/dev/mapper/cryptswap"; } ];
  services.getty.autologinUser = "root";
  services.openssh.enable = false;
  environment.systemPackages = [ daemon pkgs.cryptsetup pkgs.iproute2 ]
    ++ lib.optional settings.relayOnly pkgs.nftables
    ++ lib.optional (settings.measureResources or false) (pkgs.writeShellScriptBin "lab-resource-summary" ''
      exec ${pkgs.python3}/bin/python3 -I ${../tests/resource-summary.py} /run/peerunlock-resources.tsv --live "$@"
    '');
}
