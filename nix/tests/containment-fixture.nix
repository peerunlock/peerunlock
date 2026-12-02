# Only installed direct-address regression and recovery-reserve guests import this module.
{ config, pkgs, utils, ... }:
let
  cutoff = [ "initrd-switch-root.target" "shutdown.target" ];
  gate = "/dev/virtio-ports/org.peerunlock.gate";
  trace = "/dev/virtio-ports/org.peerunlock.starts";
  device = path: "${utils.escapeSystemdPath path}.device";
  # ExecStartPost can still read the real attach unit's lifetime peak.
  kdfPeak = mapping: ''
    dir=/run/fixture-pressure
    if [[ -f $dir/charged ]] && group=$(systemctl show -P ControlGroup systemd-cryptsetup@${mapping}.service) &&
      [[ $group == /*/systemd-cryptsetup@${mapping}.service ]]; then
      cat "/sys/fs/cgroup$group/memory.peak" > "$dir/${mapping}-peak" || :
    fi
  '';
in {
  # ss needs the AF_UNIX diagnostics handler for real receive-queue sizes.
  boot.initrd.kernelModules = [ "unix_diag" ];
  boot.initrd.systemd = {
    extraBin = {
      fixture-console-failure = toString (pkgs.writeShellScript "fixture-console-failure"
        (builtins.readFile ./console-failure.sh));
      fixture-reserve-sample = toString (pkgs.writeShellScript "fixture-reserve-sample"
        (builtins.readFile ./reserve-sample.sh));
      ss = "${pkgs.iproute2}/bin/ss";
      fixture-publisher-queue = toString (pkgs.writeShellScript "fixture-publisher-queue"
        (builtins.readFile ./publisher-queue.sh));
    };
    services = {
      peerunlock = {
        # On fault boots only, the host retains a byte per attempted start,
        # including through poweroff when there is no stage-2 journal reader.
        after = [ (device trace) ];
        preStart = ''
          if [[ $(</proc/cmdline) == *rd.systemd.wants=fixture-restart@* ]]; then
            test -c ${trace} && printf S > ${trace}
          fi
        '';
      };
      "fixture-restart@" = {
        unitConfig.DefaultDependencies = false;
        requires = [ (device gate) (device trace) ];
        after = [ (device gate) (device trace) "systemd-modules-load.service" "peerunlock.service" ];
        before = cutoff;
        conflicts = cutoff;
        serviceConfig = { Type = "exec"; RuntimeMaxSec = "180s"; UMask = "0077"; MemorySwapMax = 0; };
        scriptArgs = "%i";
        script = builtins.readFile ./resource-observer.sh + ''
          daemon=${config.boot.initrd.services.peerunlock.package}/bin/peerunlockd
          requester=${config.boot.initrd.systemd.package}/bin/.systemd-cryptsetup-wrapped
          gate=${gate}
          trace=${trace}
        '' + builtins.readFile ./restart-fixture.sh;
      };
      # Give the switch-root race its own fresh timer just before the stock
      # isolate command. The test driver requires K. Failure to obtain that
      # evidence must still let the guest switch root.
      initrd-cleanup = {
        overrideStrategy = "asDropin";
        preStart = ''
          [[ $(</proc/cmdline) == *rd.systemd.wants=fixture-restart@switch.service* ]] || exit 0
          systemctl --no-block start peerunlock.service || exit 0
          for i in {1..40}; do
            if [[ $(systemctl show -P SubState peerunlock) == running ]]; then
              systemctl kill --kill-whom=main --signal=KILL peerunlock || exit 0
              break
            fi
            sleep 0.05
          done
          for i in {1..40}; do
            if [[ $(systemctl show -P SubState peerunlock) == auto-restart ]]; then
              printf K > ${trace} || :
              break
            fi
            sleep 0.05
          done
          exit 0
        '';
      };
      "systemd-cryptsetup@cryptroot".postStart = kdfPeak "cryptroot";
      "systemd-cryptsetup@cryptswap" = {
        overrideStrategy = "asDropin";
        postStart = kdfPeak "cryptswap" + ''
          # Both KDFs have finished. Leave the device job independent of the probe.
          dir=/run/fixture-pressure
          if [[ -f $dir/charged ]] && /bin/fixture-reserve-sample > "$dir/swap-sample"; then
            mv "$dir/swap-sample" "$dir/swap-open" || :
          fi
        '';
      };
    };
  };
}
