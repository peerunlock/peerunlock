# Only the installed regression guest's second generation imports this module.
{ config, lib, pkgs, utils, ... }:
let
  cutoff = [ "initrd-switch-root.target" "shutdown.target" ];
  gate = "/dev/virtio-ports/org.peerunlock.gate";
  trace = "/dev/virtio-ports/org.peerunlock.starts";
  device = path: "${utils.escapeSystemdPath path}.device";
  timing = { StartLimitIntervalSec = "60s"; StartLimitBurst = 3; };
  recovery = {
    Restart = "on-abnormal";
    RestartSec = "5s";
    MemoryAccounting = true;
    MemorySwapMax = 0;
    OOMPolicy = "kill";
  };
in {
  # ss needs the AF_UNIX diagnostics handler for real receive-queue sizes.
  boot.initrd.kernelModules = [ "unix_diag" ];
  boot.initrd.systemd = {
    extraBin = {
      ss = "${pkgs.iproute2}/bin/ss";
      fixture-publisher-queue = toString (pkgs.writeShellScript "fixture-publisher-queue"
        (builtins.readFile ./publisher-queue.sh));
    };
    services = {
      peerunlock = {
        unitConfig = timing;
        # On fault boots only, the host retains a byte per attempted start,
        # including through poweroff when there is no stage-2 journal reader.
        after = [ (device trace) ];
        preStart = ''
          if [[ $(</proc/cmdline) == *rd.systemd.wants=fixture-restart@* ]]; then
            test -c ${trace} && printf S > ${trace}
          fi
        '';
        # Override the module's explicit Restart=no in this guest only.
        serviceConfig = recovery // { Restart = lib.mkForce recovery.Restart; };
      };
      "fixture-restart@" = {
        unitConfig.DefaultDependencies = false;
        requires = [ (device gate) (device trace) ];
        after = [ (device gate) (device trace) "systemd-modules-load.service" "peerunlock.service" ];
        before = cutoff;
        conflicts = cutoff;
        serviceConfig = { Type = "exec"; RuntimeMaxSec = "180s"; UMask = "0077"; };
        scriptArgs = "%i";
        script = ''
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
      fixture-pressure = {
        unitConfig = timing // { DefaultDependencies = false; };
        before = cutoff;
        conflicts = cutoff;
        serviceConfig = recovery // { Type = "exec"; MemoryMax = "32M"; RuntimeMaxSec = "120s"; UMask = "0077"; };
        script = ''
          set -eu
          test -f /etc/initrd-release
          cg=/sys/fs/cgroup$(systemctl show -P ControlGroup fixture-pressure.service)
          read -r own < /proc/self/cgroup
          test "$own" = "0::''${cg#/sys/fs/cgroup}"
          [[ $cg == */fixture-pressure.service ]]
          # Refuse to allocate until the actual kernel files match the fixture.
          test "$(<"$cg/memory.max")" = 33554432
          test "$(<"$cg/memory.swap.max")" = 0
          test "$(<"$cg/memory.oom.group")" = 1
          dir=/run/fixture-pressure
          mkdir -p "$dir"
          [[ ! -d $dir/2 ]] || exit 0
          attempt=$dir/1
          read -r t _ < /proc/uptime
          if [[ -d $attempt ]]; then
            test "$(<"$attempt/result")" = oom-kill
            attempt=$dir/2
          fi
          mkdir "$attempt"
          if [[ $attempt == "$dir/2" ]]; then
            # Root prompts first. The stock agent/cryptsetup owns this file.
            # Observe withdrawal of the sole publication without opening it.
            shopt -s nullglob
            asks=(/run/systemd/ask-password/ask.*)
            test "''${#asks[@]}" = 1
            printf -v held '%*s' 4194304 ""
            echo "$t $(systemctl show -P NRestarts fixture-pressure) $(<"$cg/memory.current")" > "$dir/recovered"
            until [[ ! -e ''${asks[0]} ]]; do sleep 0.02; done
            test ! -b /dev/mapper/cryptroot
          fi
          read -r t _ < /proc/uptime
          echo "$t $cg $(<"$cg/memory.max") $(<"$cg/memory.swap.max") $(<"$cg/memory.oom.group")" > "$attempt/start"
          cat "$cg/memory.events.local" > "$attempt/before"
          sleep 120 &
          echo "$!" > "$attempt/witness"
          # At most two invocations reach this allocation in the entire boot.
          # Each requests one 48 MiB userspace buffer and discards its output.
          exec dd if=/dev/zero of=/dev/null bs=48M count=1 iflag=fullblock status=none
        '';
        postStop = ''
          set -eu
          dir=/run/fixture-pressure/1
          if [[ -d /run/fixture-pressure/2 ]]; then dir=/run/fixture-pressure/2; fi
          if [[ -d $dir && ! -f $dir/result ]]; then
            cg=/sys/fs/cgroup$(systemctl show -P ControlGroup fixture-pressure.service)
            read -r t _ < /proc/uptime
            echo "$t $EXIT_CODE $EXIT_STATUS" > "$dir/termination"
            cat "$cg/memory.events.local" > "$dir/after"
            cat "$cg/memory.events" > "$dir/events"
            cat "$cg/memory.peak" > "$dir/peak"
            # ExecStopPost is still in the unit, after the main and witness died.
            test ! -e "/proc/$(<"$dir/witness")/exe"
            echo "$SERVICE_RESULT" > "$dir/result"
          fi
        '';
      };
    };
  };
}
