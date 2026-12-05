# Evaluated both to prebuild offline inputs and inside the installer with the
# public IDs generated in the independent client. No private files are inputs.
{ nixpkgs, craneSrc, buildIdentity, system, peers, identityFile ? "/etc/peerunlock/identity", measure ? false }:
let
  daemon = nixpkgs.legacyPackages.${system}.callPackage ../package.nix {
    inherit craneSrc buildIdentity;
    name = "peerunlockd";
  };
in import (nixpkgs.outPath + "/nixos") {
  inherit system;
  configuration = { config, lib, pkgs, modulesPath, utils, ... }:
    let
      rootUuid = "3270a759-c596-40ca-b7af-3ba9638a97d4";
      swapUuid = "eda8896a-80b2-42ab-9d38-5bc4152f09ac";
      eventPort = "/dev/virtio-ports/org.peerunlock.events";
      eventDevice = "${utils.escapeSystemdPath eventPort}.device";
      serial = (import (modulesPath + "/../lib/qemu-common.nix") { inherit (pkgs) lib stdenv; }).qemuSerialDevice;
      # No ordering changes to the daemon or its stop transaction on healthy
      # boots. Fault units are pulled in only by a disposable entry's rd.systemd.wants.
      fault = command: {
        unitConfig.DefaultDependencies = false;
        after = [ "initrd-nixos-copy-secrets.service" ];
        before = [ "peerunlock.service" ];
        serviceConfig = { Type = "oneshot"; ExecStart = command; UMask = "0077"; };
      };
    in {
      imports = [
        ../modules/peerunlock.nix
        (modulesPath + "/profiles/qemu-guest.nix")
        (modulesPath + "/testing/test-instrumentation.nix")
      ] ++ lib.optional measure ./resource-observer.nix
        # The prior generation exercises the shipped service on the first cold boot.
        ++ lib.optional (!measure && identityFile == "/etc/peerunlock/identity") ./containment-fixture.nix;
      system.stateVersion = "26.05";
      documentation.enable = false;
      testing.initrdBackdoor = false;
      networking.hostName = "installed";
      networking.useDHCP = false;
      boot.loader.systemd-boot.enable = true;
      boot.loader.timeout = 0;
      boot.loader.efi.canTouchEfiVariables = false;
      boot.kernelParams = lib.mkAfter [ "console=${serial},115200" ];
      boot.initrd = {
        prepend = lib.mkForce [];
        compressor = "gzip";
        # An ordinary recursive directory secret, outside the managed identity.
        secrets."/etc/fixture-provisioned" = "/etc/fixture-input";
        systemd.network = {
          enable = true;
          networks."10-qualification" = {
            # VLAN 1, third node in the driver's sorted client/installer/server list.
            matchConfig.MACAddress = "52:54:00:12:01:03";
            address = [ "192.168.1.3/24" ];
          };
        };
        luks.devices = {
          cryptroot = {
            device = "/dev/disk/by-uuid/${rootUuid}";
            allowDiscards = true;
            crypttabExtraOpts = [ "x-initrd.attach" "tries=3" "password-cache=yes" ];
          };
          cryptswap = {
            device = "/dev/disk/by-uuid/${swapUuid}";
            crypttabExtraOpts = [ "x-initrd.attach" "password-cache=yes" ];
          };
        };
        services.peerunlock = {
          enable = true;
          package = daemon;
          authorizedPeers = peers;
          target = "cryptroot";
          inherit identityFile;
          listenPort = 4477;
          listenAddresses = [ "0.0.0.0" ];
          directOnly = true;
        };
        systemd.services = {
          peerunlock.postStop = lib.mkIf (!measure) (builtins.readFile ./service-stop-evidence.sh);
          initrd-nixos-copy-secrets.serviceConfig.ExecStartPost = "/bin/test ! -s /etc/peerunlock/identity";
          # Fixed observations on the actual generated unit. Neither hook can
          # unlock anything or run commands received over the network.
          "systemd-cryptsetup@cryptroot" = {
            overrideStrategy = "asDropin";
            requires = [ eventDevice ];
            after = [ eventDevice ];
            preStart = ''
              set -eu
              test -f /etc/initrd-release
              test ! -e /dev/mapper/cryptroot
              test ! -e /dev/mapper/cryptswap
              touch /run/fixture-started-locked
              printf L > ${eventPort}
            '';
            postStart = ''
              read -r uptime _ < /proc/uptime
              echo "$uptime" > /run/fixture-root-open
              printf U > ${eventPort}
              for nic in /sys/class/net/*; do
                if [[ $(cat "$nic/address") == 52:54:00:12:01:03 ]]; then
                  cat "$nic/carrier" > /run/fixture-vlan-carrier || echo unknown > /run/fixture-vlan-carrier
                fi
              done
              # Record observations. An absent credential must never make
              # cryptsetup fail after the console administrator opened root.
              if [[ -e /.initrd-secrets/etc/peerunlock/identity ]]; then
                touch /run/fixture-staging-remains
              fi
              if [[ -f /etc/fixture-provisioned/nested/record ]]; then
                sha256sum /etc/fixture-provisioned/nested/record > /run/fixture-other-secret
              fi
              if [[ -e /etc/peerunlock/identity || -L /etc/peerunlock/identity ]]; then
                stat -c '%u:%a:%s' /etc/peerunlock/identity > /run/fixture-credential
              else
                echo missing > /run/fixture-credential
              fi
            '';
          };
          # Root prompts first, including on the wrong-password boot. Systemd
          # then reads its own cache for swap without racing a second prompt.
          "systemd-cryptsetup@cryptswap" = {
            overrideStrategy = "asDropin";
            after = [ "systemd-cryptsetup@cryptroot.service" ];
          };
          # Recovery boots only. Observe the stock agent's serial tty without
          # reading from it. Its prompt is printed before echo is disabled.
          fixture-console-ready = {
            unitConfig.DefaultDependencies = false;
            serviceConfig = { Type = "oneshot"; TimeoutStartSec = "90s"; };
            script = ''
              set -eu
              ready=C
              case " $(</proc/cmdline) " in
                *" rd.systemd.wants=fixture-absent-identity.service "*)
                  ready=A
                  diagnosis='identity at /etc/peerunlock/identity: No such file or directory' ;;
                *" rd.systemd.wants=fixture-invalid-history.service "*)
                  ready=H
                  diagnosis='cannot lock or validate the per-boot attempt record' ;;
              esac
              root_pending() {
                for ask in /run/systemd/ask-password/ask.*; do
                  [[ -f "$ask" ]] || continue
                  while IFS= read -r field; do
                    if [[ "$field" == 'Id=cryptsetup:/dev/disk/by-uuid/${rootUuid}' ]]; then return 0; fi
                  done < "$ask"
                done
                return 1
              }
              until root_pending && systemctl is-active --quiet systemd-ask-password-console.service &&
                modes=$(LC_ALL=C stty -F /dev/${serial} -a) &&
                [[ $modes =~ [[:space:]]-echo([[:space:];]|$) && $modes =~ [[:space:]]-icanon([[:space:];]|$) ]] &&
                { [[ $ready == C ]] || fixture-console-failure "$diagnosis" /dev/mapper; }; do
                sleep 0.1
              done
              printf '%s' "$ready" > ${eventPort}
            '';
          };
          # Only the link-loss boot requests this unit. Hold the verified
          # cryptsetup publisher until QEMU disconnects its NIC after retirement.
          fixture-link-loss = {
            unitConfig.DefaultDependencies = false;
            after = [ "peerunlock.service" ];
            serviceConfig = { Type = "oneshot"; TimeoutStartSec = "100s"; };
            script = ''
              set -eu
              pause_until_event() {
                if (( SECONDS >= 90 )); then
                  echo "fixture-link-loss timed out waiting for $1" >&2
                  exit 1
                fi
                sleep 0.1
              }
              pid=
              while [[ -z "$pid" ]]; do
                for ask in /run/systemd/ask-password/ask.*; do
                  [[ -f "$ask" ]] || continue
                  id= candidate=
                  while IFS='=' read -r key value; do
                    case "$key" in Id) id=$value;; PID) candidate=$value;; esac
                  done < "$ask"
                  if [[ "$id" == "cryptsetup:/dev/disk/by-uuid/${rootUuid}" ]]; then
                    pid=$candidate
                    break
                  fi
                done
                [[ -n "$pid" ]] || pause_until_event 'root password request'
              done
              test "/proc/$pid/exe" -ef "${config.boot.initrd.systemd.package}/bin/.systemd-cryptsetup-wrapped"
              kill -STOP "$pid"
              trap 'kill -CONT "$pid"' EXIT
              trap 'exit 1' TERM INT
              until [[ $(<"/proc/$pid/stat") == *") T "* ]]; do pause_until_event 'stopped publisher'; done
              printf P > ${eventPort}
              until [[ -f /run/peerunlockd.attempt && $(stat -c %s /run/peerunlockd.attempt) == 64 ]]; do
                pause_until_event 'one retired request'
              done
              printf R > ${eventPort}
              for nic in /sys/class/net/*; do
                if [[ $(cat "$nic/address") == 52:54:00:12:01:03 ]]; then
                  until [[ $(cat "$nic/carrier") == 0 ]]; do pause_until_event 'disconnected NIC'; done
                  touch /run/fixture-link-loss-complete
                  exit 0
                fi
              done
              exit 1
            '';
          };
          fixture-invalid-identity = fault "/bin/truncate -s 0 /etc/peerunlock/identity";
          fixture-absent-identity = fault "/bin/rm -- /etc/peerunlock/identity";
          fixture-invalid-history = (fault "/bin/touch /run/peerunlockd.attempt") // {
            postStart = ''
              printf 'PUHIST1\nx' > /run/peerunlockd.attempt
              stat -c %i /run/peerunlockd.attempt > /run/fixture-corrupt-inode
            '';
          };
        };
      };
      # This is the installed stage-2 test service. Its own greeting and
      # command stream still belong exclusively to the NixOS test driver.
      systemd.services.backdoor = {
        requires = [ eventDevice ];
        after = [ eventDevice ];
        preStart = "printf B > ${eventPort}";
      };
      fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
      fileSystems."/boot" = {
        device = "/dev/disk/by-label/PUESP";
        fsType = "vfat";
        options = [ "uid=0" "gid=0" "fmask=0077" "dmask=0077" ];
      };
      swapDevices = [ { device = "/dev/mapper/cryptswap"; } ];
      environment.systemPackages = [ daemon pkgs.cryptsetup pkgs.python3 pkgs.iproute2 pkgs.cpio ];
    };
}
