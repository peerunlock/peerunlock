{ pkgs, packages, reuse ? false }:

let
  vault = "3270a759-c596-40ca-b7af-3ba9638a97d4";
  aux = "eda8896a-80b2-42ab-9d38-5bc4152f09ac";
  cache = if reuse then "yes" else "no";
  cryptsetup = "${pkgs.systemd}/bin/systemd-cryptsetup";
  # Pinned nixpkgs wraps the public launcher to supply the token library path.
  # Pin the executable which actually holds the request descriptors.
  requester = "${pkgs.systemd}/bin/.systemd-cryptsetup-wrapped";
  python = pkgs.python3.withPackages (p: [ p.pexpect ]);
  fixture = "${python}/bin/python ${./unlock-fixture.py}";
  volume = name: uuid: tries: {
    # Same attach operation and shared keyring as crypttab-generated services.
    # Start only after the harness has formatted the secondary disks.
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
      KeyringMode = "shared";
      ExecStart = "${cryptsetup} attach ${name} /dev/disk/by-uuid/${uuid} none luks,tries=${toString tries},password-cache=${cache}";
      ExecStop = "${cryptsetup} detach ${name}";
    };
  };
in pkgs.testers.runNixOSTest {
  name = if reuse then "peerunlock-systemd-cache" else "peerunlock-unlock";
  defaults.virtualisation = {
    restrictNetwork = true;
    additionalPaths = [ python "${./unlock-fixture.py}" ];
  };
  nodes.client.environment.systemPackages = [ packages.peerunlock ];
  nodes.server = { config, ... }: {
    virtualisation.emptyDiskImages = [
      { size = 256; driveConfig.deviceExtraOpts.serial = "peerunlock-vault"; }
      { size = 192; driveConfig.deviceExtraOpts.serial = "peerunlock-aux"; }
    ];
    virtualisation.memorySize = 1536;
    boot.kernelModules = [ "dm-crypt" ];
    environment.systemPackages = [ packages.peerunlockd pkgs.cryptsetup pkgs.systemd pkgs.util-linux ];
    networking.firewall.allowedUDPPorts = [ 4477 ];
    systemd.services.test-vault = volume "vault" vault 3;
    systemd.services.test-aux = volume "aux" aux 3;
    systemd.services.test-last-try = pkgs.lib.mkIf (!reuse) (volume "vault" vault 1);
    systemd.services.peerunlock-test.serviceConfig = {
      LimitCORE = 0;
      EnvironmentFile = "/run/test-allowlist";
      ExecStart = "${packages.peerunlockd}/bin/peerunlockd --identity-file /run/server.key serve --listen-address ${config.networking.primaryIPAddress} --listen-port 4477 --direct-only --authorized-peer $CLIENT_ID --luks-uuid ${vault} --mapping vault --systemd-cryptsetup ${requester}";
    };
  };

  testScript = { nodes }: ''
    import re
    from datetime import timedelta

    start_all()
    server.wait_for_unit("multi-user.target")
    client.wait_for_unit("multi-user.target")
    fixture = "${fixture}"
    reuse = ${if reuse then "True" else "False"}
    addr = "${nodes.server.networking.primaryIPAddress}:4477"
    sid = server.succeed("peerunlockd --identity-file /run/server.key init 2>/dev/null").strip()
    cid = client.succeed("peerunlock --identity-file /run/client.key init 2>/dev/null").strip()
    other = client.succeed("peerunlock --identity-file /run/other.key init 2>/dev/null").strip()
    assert len({sid, cid, other}) == 3 and all(re.fullmatch("[0-9a-f]{64}", i) for i in [sid, cid, other])
    for vm in (server, client):
        vm.succeed(f"echo {sid} >/run/test-server-id")
    client.succeed(f"echo {addr} >/run/test-address")

    def authorize(peer: str) -> None:
        startup = timedelta(seconds=30)
        invocation = "systemctl show --property=InvocationID --value peerunlock-test.service"
        previous = server.succeed(invocation, timeout=startup).strip()
        # The driver has a controlling tty and both disks can have live prompts.
        # Only the explicit PTY interactions below should answer them.
        server.succeed(f"echo CLIENT_ID={peer} >/run/test-allowlist",
                       "systemctl --no-ask-password --no-block restart peerunlock-test.service",
                       timeout=startup)
        # A port check alone could see the old daemon before the queued restart.
        server.wait_until_succeeds(
            f'current=$({invocation}) && test -n "$current" && test "$current" != "{previous}"'
            " && systemctl is-active --quiet peerunlock-test.service"
            f" && ss -Hlun 'sport = :4477' | grep -F {addr}",
            timeout=startup)

    server.succeed("udevadm settle")
    server.succeed(f"{fixture} prepare /dev/disk/by-id/virtio-peerunlock-vault vault ${vault} vault")
    aux_key = "vault" if reuse else "aux"
    server.succeed(f"{fixture} prepare /dev/disk/by-id/virtio-peerunlock-aux aux ${aux} {aux_key}", "udevadm settle",
                   "test ! -e /dev/mapper/vault && test ! -e /dev/mapper/aux")
    server.succeed("systemctl --no-ask-password --no-block start test-vault test-aux")
    def request(uuid: str) -> str:
        cmd = f"grep -lxF 'Id=cryptsetup:/dev/disk/by-uuid/{uuid}' /run/systemd/ask-password/ask.*"
        server.wait_until_succeeds(cmd, timeout=timedelta(seconds=60))
        paths = server.succeed(cmd, timeout=timedelta(seconds=30)).splitlines()
        assert len(paths) == 1
        return paths[0]

    first = request("${vault}")
    unrelated = request("${aux}")
    server.succeed(f"test /proc/$(sed -n 's/^PID=//p' {first})/exe -ef ${requester}")
    authorize(cid)
    status = f"status {sid} --direct-addr {addr}"
    def awaiting() -> None:
        assert client.succeed("peerunlock --identity-file /run/client.key " + status).split() == [sid, "awaiting", "unlock", "direct"]
    awaiting()
    assert "unauthorized" in client.fail("peerunlock --identity-file /run/other.key " + status)
    if not reuse:
        client.succeed(f"{fixture} interact cancel")
        assert request("${vault}") == first
        # Revoke after status but before the independently authorized submission connection.
        client.succeed(f"systemd-run --setenv=PATH=\"$PATH\" --unit=held-prompt {fixture} interact revoked")
        client.wait_until_succeeds("test -e /run/revoked-ready")
        authorize(other)
        client.succeed("touch /run/revoked-continue")
        client.wait_until_succeeds("test -e /run/revoked-verified")
        authorize(cid)
        assert request("${vault}") == first
        print(client.succeed(f"{fixture} interact renew"))
        server.succeed("test ! -e /dev/mapper/vault && test ! -e /dev/mapper/aux")
        assert request("${vault}") != first and request("${aux}") == unrelated
        awaiting()

    print(client.succeed(f"{fixture} interact correct"))
    server.wait_for_unit("test-vault.service", timeout=timedelta(seconds=90))
    server.succeed(f"{fixture} verify vault /dev/disk/by-id/virtio-peerunlock-vault")
    if not reuse:
        server.succeed("test ! -e /dev/mapper/aux")
        assert request("${aux}") == unrelated
        server.succeed(f"{fixture} local aux")
    # With caching enabled both prompts were pending and only vault received a
    # remote answer. systemd must satisfy aux independently using its shared keyring.
    server.wait_for_unit("test-aux.service", timeout=timedelta(seconds=90))
    server.succeed(f"{fixture} verify aux /dev/disk/by-id/virtio-peerunlock-aux")
    if not reuse:
        server.succeed("systemctl --no-ask-password stop test-vault", "udevadm settle", "test ! -e /dev/mapper/vault",
                       "systemctl --no-ask-password --no-block start test-vault")
        request("${vault}")
        client.succeed(f"systemd-run --setenv=PATH=\"$PATH\" --unit=console-race {fixture} interact console-won")
        client.wait_until_succeeds("test -e /run/console-won-ready")
        server.succeed(f"{fixture} local vault")
        server.wait_for_unit("test-vault.service", timeout=timedelta(seconds=90))
        server.succeed(f"{fixture} verify vault /dev/disk/by-id/virtio-peerunlock-vault")
        client.succeed("touch /run/console-won-continue")
        client.wait_until_succeeds("test -e /run/console-won-verified")

    if not reuse:
        # Freeze the verified publisher at its live password socket. A stopped
        # process still owns the descriptors and the kernel queues one datagram.
        # No daemon hook or shortened production deadline is involved.
        command_limit = timedelta(seconds=40)
        for case in ("observe-console", "timeout", "service-failed", "lost-result"):
            with subtest(f"Accepted local handoff: {case}"):
                unit = "test-last-try" if case == "service-failed" else "test-vault"
                server.succeed("systemctl --no-ask-password stop test-vault",
                               "udevadm settle && test ! -e /dev/mapper/vault",
                               f"systemctl --no-ask-password --no-block start {unit}", timeout=command_limit)
                ask = request("${vault}")
                pid = int(server.succeed(f"sed -n 's/^PID=//p' {ask}", timeout=command_limit).strip())
                socket = server.succeed(f"sed -n 's/^Socket=//p' {ask}", timeout=command_limit).strip()
                assert re.fullmatch("/run/systemd/ask-password/+sck[.][a-zA-Z0-9]+", socket)
                # A connected sender can put the receiving datagram socket in
                # ESTAB. Match its literal local address and read Recv-Q.
                receive_queue = (f"ss -xanH | awk -v path='{socket}' "
                                 """'$1 == "u_dgr" && $5 == path {print $3}'""")
                extent = "stat -c %s /run/peerunlockd.attempt"
                before = int(server.succeed(extent, timeout=command_limit))
                server.succeed(f"test /proc/{pid}/exe -ef ${requester}", f"kill -STOP {pid}", timeout=command_limit)
                try:
                    assert server.succeed(receive_queue, timeout=command_limit).strip() == "0", "expected one empty requester queue"
                    if case == "observe-console":
                        # Queue the console's correct answer first. The publisher can consume
                        # it only after the remote transaction with incorrect bytes is active.
                        server.succeed(f"{fixture} local vault", timeout=command_limit)
                        assert int(server.succeed(receive_queue, timeout=command_limit)) > 0
                        client.succeed(f'systemd-run --setenv=PATH="$PATH" --unit={case} {fixture} interact {case}',
                                       timeout=command_limit)
                        server.wait_until_succeeds(f'test "$({extent})" -eq {before + 56}', timeout=timedelta(seconds=30))
                        # A status snapshot after retirement acquires the mutex after the send.
                        client.wait_until_succeeds(
                            f"peerunlock --identity-file /run/client.key {status} | grep -F 'not awaiting unlock'",
                            timeout=timedelta(seconds=30))
                        server.succeed(f"kill -CONT {pid}", timeout=command_limit)
                        client.wait_for_file(f"/run/{case}-verified", timeout=timedelta(seconds=90))
                        server.wait_for_unit("test-vault.service", timeout=timedelta(seconds=90))
                        server.succeed(f"{fixture} verify vault /dev/disk/by-id/virtio-peerunlock-vault", timeout=command_limit)
                        assert int(server.succeed(extent, timeout=command_limit)) == before + 56
                        continue
                    client.succeed("rm -f /run/held-no-pending-{ready,continue,verified}",
                                   'systemd-run --setenv=PATH="$PATH" '
                                   f"--unit=held-{case} {fixture} interact held-no-pending", timeout=command_limit)
                    client.wait_for_file("/run/held-no-pending-ready", timeout=timedelta(seconds=30))
                    client.succeed('systemd-run --setenv=PATH="$PATH" '
                                   f"--unit={case} {fixture} interact {case}", timeout=command_limit)
                    server.wait_until_succeeds(f'test "$({receive_queue})" -gt 0', timeout=timedelta(seconds=30))
                    assert int(server.succeed(extent, timeout=command_limit)) == before + 56
                    if case == "lost-result":
                        client.block()
                    if case == "service-failed":
                        # Real cryptsetup exhausts its last try and cleans up
                        # its publication. SIGKILL would strand a stale file.
                        server.succeed(f"kill -CONT {pid}", timeout=command_limit)
                        server.wait_until_succeeds("systemctl is-failed test-last-try.service", timeout=command_limit)
                        assert server.succeed("systemctl show -P Result test-last-try", timeout=command_limit).strip() == "exit-code"
                    # Explicit server Unknown after 60s vs no valid result
                    # across a disconnected link. Neither can imply cancellation.
                    client.wait_for_file(f"/run/{case}-verified", timeout=timedelta(seconds=100))
                    print(client.succeed(f"journalctl -u {case}.service --no-pager -o cat", timeout=command_limit))
                    if case == "lost-result":
                        client.unblock()
                    server.succeed("test ! -e /dev/mapper/vault", timeout=command_limit)
                    authorize(cid)
                    assert client.succeed("peerunlock --identity-file /run/client.key " + status, timeout=command_limit).split() == [
                        sid, "not", "awaiting", "unlock", "direct"]
                    if case == "service-failed":
                        server.succeed(f"test ! -e {ask}", timeout=command_limit)
                    else:
                        assert request("${vault}") == ask
                    client.succeed("touch /run/held-no-pending-continue", timeout=command_limit)
                    client.wait_for_file("/run/held-no-pending-verified", timeout=timedelta(seconds=30))
                    assert int(server.succeed(extent, timeout=command_limit)) == before + 56
                    if case != "service-failed":
                        # Late completion after a timed-out or disconnected
                        # client and a daemon restart, with no second answer.
                        server.succeed(f"kill -CONT {pid}", timeout=command_limit)
                    else:
                        server.succeed("systemctl --no-ask-password --no-block start test-vault", timeout=command_limit)
                        assert request("${vault}") != ask
                        awaiting()
                        server.succeed(f"{fixture} local vault", timeout=command_limit)
                    server.wait_for_unit("test-vault.service", timeout=timedelta(seconds=90))
                    server.succeed(f"{fixture} verify vault /dev/disk/by-id/virtio-peerunlock-vault", timeout=command_limit)
                    assert int(server.succeed(extent, timeout=command_limit)) == before + 56
                finally:
                    if case == "lost-result":
                        client.unblock()
                    # Do not leave a stopped service on a driver assertion.
                    server.execute(f"systemctl --no-ask-password kill --signal=CONT {unit}", timeout=command_limit)
    server.succeed("systemctl --no-ask-password stop peerunlock-test test-vault test-aux",
                   "udevadm settle", "test ! -e /dev/mapper/vault && test ! -e /dev/mapper/aux")
  '';
}
