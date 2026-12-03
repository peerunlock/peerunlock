{ pkgs, packages, module }:
let
  rootUuid = "3270a759-c596-40ca-b7af-3ba9638a97d4";
  swapUuid = "eda8896a-80b2-42ab-9d38-5bc4152f09ac";
  placeholder = pkgs.lib.concatStrings (pkgs.lib.replicate 64 "0");
  python = pkgs.python3.withPackages (p: [ p.pexpect ]);
  guest = "${pkgs.python3}/bin/python ${./smoke-guest.py}";
  volume = uuid: {
    device = "/dev/disk/by-uuid/${uuid}";
    crypttabExtraOpts = [ "x-initrd.attach" "password-cache=yes" ];
  };
in pkgs.testers.runNixOSTest {
  name = "peerunlock-smoke";
  qemu.forceAccel = true;
  defaults.virtualisation.restrictNetwork = true;
  nodes.client = {
    virtualisation.memorySize = 1024;
    boot.kernelModules = [ "loop" "dm-crypt" ];
    environment.systemPackages = [ packages.peerunlock pkgs.cryptsetup pkgs.e2fsprogs pkgs.util-linux ];
  };
  nodes.server = { config, modulesPath, ... }:
    let
      serial = (import (modulesPath + "/../lib/qemu-common.nix") { inherit (pkgs) lib stdenv; }).qemuSerialDevice;
    in {
      imports = [ module ];
      testing.initrdBackdoor = false;
      # The driver reaches stage 2 over the test backdoor, including with both links down.
      networking.useDHCP = false;
      virtualisation = {
        cores = 2;
        memorySize = 2048;
        diskImage = null;
        useDefaultFilesystems = false;
        fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
        mountHostNixStore = true;
        writableStore = false;
        directBoot = { enable = true; initrd = "enrolled-initrd"; };
        qemu.consoles = [ "${serial},115200" ];
        qemu.drives = map (name: {
          inherit name;
          file = "${name}.raw";
          driveExtraOpts.format = "raw";
          deviceExtraOpts.serial = name;
        }) [ "cryptroot" "cryptswap" ];
      };
      swapDevices = [ { device = "/dev/mapper/cryptswap"; } ];
      environment.systemPackages = [ pkgs.util-linux pkgs.iproute2 pkgs.procps ];
      boot.initrd = {
        luks.devices = { cryptroot = volume rootUuid; cryptswap = volume swapUuid; };
        systemd.network.enable = true;
        systemd.network.networks."10-smoke" = {
          matchConfig.MACAddress = "52:54:00:12:01:02";
          address = [ "${config.networking.primaryIPAddress}/24" ];
        };
        services.peerunlock = {
          enable = true;
          package = packages.peerunlockd;
          authorizedPeers.client = placeholder;
          target = "cryptroot";
          runtimeIdentityFile = "/run/credentials/peerunlock.service/identity";
        };
        systemd.services = {
          peerunlock.serviceConfig.LoadCredential = "identity:/smoke/identity";
          "systemd-cryptsetup@cryptroot" = {
            overrideStrategy = "asDropin";
            preStart = ''
              test -f /etc/initrd-release && test ! -e /dev/mapper/cryptroot && test ! -e /dev/mapper/cryptswap || exit 1
              cat /proc/sys/kernel/random/boot_id > /run/smoke-started-locked
            '';
          };
          "systemd-cryptsetup@cryptswap" = {
            overrideStrategy = "asDropin";
            after = [ "systemd-cryptsetup@cryptroot.service" ];
          };
          # Report readiness only after the stock root prompt is reading without echo.
          smoke-console = {
            unitConfig.DefaultDependencies = false;
            serviceConfig = { Type = "oneshot"; TimeoutStartSec = "90s"; };
            script = ''
              offline() {
                for nic in /sys/class/net/*; do
                  if [[ $(cat "$nic/address") == 52:54:00:12:01:02 ]]; then
                    [[ $(cat "$nic/carrier" 2>/dev/null) == 0 ]]
                    return
                  fi
                done
                return 1
              }
              root_pending() {
                local ask field
                for ask in /run/systemd/ask-password/ask.*; do
                  [[ -f "$ask" ]] || continue
                  while IFS= read -r field; do
                    [[ "$field" != 'Id=cryptsetup:/dev/disk/by-uuid/${rootUuid}' ]] || return 0
                  done < "$ask"
                done
                return 1
              }
              previous="observer startup"
              trap 'echo "<3>smoke console stopped while waiting for $previous" > /dev/kmsg; exit 1' TERM
              while true; do
                if ! offline; then
                  waiting="disconnected VLAN"
                elif ! root_pending; then
                  waiting="cryptroot password request"
                elif ! systemctl is-active --quiet systemd-ask-password-console.service; then
                  waiting="stock console agent"
                elif modes=$(LC_ALL=C stty -F /dev/${serial} -a) &&
                  [[ $modes =~ [[:space:]]-echo([[:space:];]|$) && $modes =~ [[:space:]]-icanon([[:space:];]|$) ]]; then
                  break
                else
                  waiting="hidden input on ${serial}"
                fi
                if [[ "$waiting" != "$previous" ]]; then
                  echo "<5>smoke console waiting for $waiting" > /dev/kmsg
                  previous=$waiting
                fi
                sleep 0.1
              done
              test ! -e /dev/mapper/cryptroot && test ! -e /dev/mapper/cryptswap || exit 1
              echo '<5>smoke offline console ready' > /dev/kmsg
            '';
          };
        };
      };
    };
  testScript = { nodes }:
    let initrd = nodes.server.boot.initrd.systemd;
    in assert nodes.server.networking.primaryIPAddress == "192.168.1.2";
    assert nodes.server.virtualisation.restrictNetwork && nodes.client.virtualisation.restrictNetwork;
    assert !nodes.server.boot.initrd.services.peerunlock.directOnly;
    ''
      address = "${nodes.server.networking.primaryIPAddress}:61212"
      base_image = "${nodes.server.system.build.initialRamdisk}/${nodes.server.system.boot.loader.initrdFile}"
      unit_file = "${initrd.contents."/etc/systemd/system".source}/peerunlock.service"
      placeholder = "${placeholder}"
      daemon = "${packages.peerunlockd}/bin/peerunlockd"
      cpio = "${pkgs.cpio}/bin/cpio"
      fixture_file = "${./smoke-guest.py}"
      guest = "${guest}"
      volumes = "${rootUuid} ${swapUuid}"
      interact = "${python}/bin/python ${./unlock-fixture.py} interact correct"
      ${builtins.readFile ./smoke.py}
    '';
}
