{ pkgs, packages }:

pkgs.testers.runNixOSTest {
  name = "peerunlock-connectivity";

  defaults = {
    users.users.operator.isNormalUser = true;
    virtualisation.restrictNetwork = true;
  };
  nodes.client.environment.systemPackages = [ packages.peerunlock ];
  nodes.server = {
    environment.systemPackages = [ packages.peerunlockd ];
    networking.firewall.allowedUDPPorts = [ 61212 ];
    # The fixture supplies one --authorized-peer argument per verified ID.
    # systemd expands the standalone $AUTHORIZED_PEERS into separate arguments.
    systemd.services.peerunlock-test.serviceConfig = {
      User = "operator";
      # socket(AF_INET6) returns EAFNOSUPPORT for this service.
      RestrictAddressFamilies = "~AF_INET6";
      EnvironmentFile = "/run/peerunlock-test.env";
      ExecStart = "${packages.peerunlockd}/bin/peerunlockd --identity-file /home/operator/server.key serve $LISTEN_OPTIONS $AUTHORIZED_PEERS";
    };
  };

  testScript = { nodes }: ''
    import re
    from datetime import timedelta
    from shlex import quote

    start_all()
    client.wait_for_unit("multi-user.target")
    server.wait_for_unit("multi-user.target")

    def as_operator(command: str) -> str:
        return "su - operator -c " + quote(command)

    def cli(arguments: str) -> str:
        return as_operator("peerunlock " + arguments)

    daemon = "${packages.peerunlockd}/bin/peerunlockd --identity-file /home/operator/server.key"
    server.succeed(as_operator(daemon + " init"))
    client.succeed(cli("init"), cli("--identity-file revoked.key init"), cli("--identity-file other.key init"))
    server_id = server.succeed(as_operator(daemon + " id")).strip()
    client_id = client.succeed(cli("id")).strip()
    revoked_id = client.succeed(cli("--identity-file revoked.key id")).strip()
    other_id = client.succeed(cli("--identity-file other.key id")).strip()
    ids = {server_id, client_id, revoked_id, other_id}
    assert len(ids) == 4 and all(re.fullmatch(r"[0-9a-f]{64}", i) for i in ids)

    ip = "${nodes.server.networking.primaryIPAddress}"

    def write_allowlist(*peers: str, listeners: str) -> None:
        flags = " ".join(f"--authorized-peer {peer}" for peer in peers)
        server.succeed(f"echo 'AUTHORIZED_PEERS={flags}' > /run/peerunlock-test.env",
                       f"echo 'LISTEN_OPTIONS={listeners}' >> /run/peerunlock-test.env")

    address = f"{ip}:61212"
    ping = f"ping --direct-addr {address}"
    write_allowlist(client_id, revoked_id, listeners=f"--listen-address {ip}")
    server.succeed("systemctl start peerunlock-test")

    startup = timedelta(seconds=30)  # daemon bind deadline is 20s

    def wait_for_bind(expected: str) -> None:
        probe = f"ss -Hlun 'sport = :61212' | grep -F {expected}"
        try:
            server.wait_until_succeeds(f"systemctl is-failed --quiet peerunlock-test || {probe}", timeout=startup)
            server.succeed("systemctl is-active --quiet peerunlock-test", probe, timeout=startup)
        except Exception:
            print(server.succeed("journalctl -b -u peerunlock-test -n 25 -o cat --no-pager",
                                 "ss -Hlun 'sport = :61212'", timeout=startup))
            raise

    wait_for_bind(address)

    client.succeed(cli(f"pair homeserver {server_id}"))

    def expect_pong(arguments: str) -> None:
        output = client.succeed(cli(arguments)).splitlines()
        assert f"Connected. Authenticated server {server_id}" in output, output
        assert "Received Pong." in output and "Current path: direct" in output, output

    def expect_denied(arguments: str) -> None:
        output = client.fail(cli(arguments) + " 2>&1")
        assert f"Connected. Authenticated server {server_id}" in output, output
        assert "No valid Pong" in output and "Received Pong." not in output, output

    status = f"status --direct-addr {address}"
    home_status = f"{status} homeserver"
    revoked_status = f"--identity-file revoked.key {home_status}"

    def expect_unavailable(arguments: str, target: str = "homeserver") -> None:
        output = client.succeed(cli(arguments)).splitlines()
        assert output == [f"{target}\tstatus unavailable\tdirect"], output

    def expect_status_denied(arguments: str) -> None:
        output = client.fail(cli(arguments) + " 2>&1").splitlines()
        assert output == ["homeserver\tunauthorized\t-"], output

    expect_unavailable(home_status)
    unlock = client.fail(cli(f"unlock homeserver --direct-addr {address}") + " </dev/null 2>&1")
    assert unlock.splitlines() == ["peerunlock: passphrase not submitted: status unavailable"], unlock
    expect_unavailable(revoked_status)
    expect_unavailable(f"{status} {server_id}", server_id)
    expect_status_denied(f"--identity-file other.key {home_status}")

    home_ping = f"{ping} homeserver"
    revoked_ping = f"--identity-file revoked.key {home_ping}"
    expect_pong(home_ping)
    expect_pong(revoked_ping)
    expect_pong(f"{ping} {server_id}")
    expect_denied(f"--identity-file other.key {home_ping}")

    # Use an ID distinct from both the dialer and the listening server.
    client.succeed(cli(f"pair wrong-server {other_id}"))
    mismatch = client.fail(cli(f"{ping} wrong-server") + " 2>&1")
    assert "Connected." not in mismatch and "Received Pong." not in mismatch, mismatch
    assert "authenticated connection failed" in mismatch or "connection timed out" in mismatch, mismatch

    wrong_status = client.fail(cli(f"{status} wrong-server") + " 2>&1").splitlines()
    assert wrong_status == ["wrong-server\tserver identity verification failed\t-"], wrong_status

    write_allowlist(client_id, listeners="")
    server.succeed("systemctl restart peerunlock-test")
    wait_for_bind("0.0.0.0:61212")
    server.wait_until_succeeds("journalctl -b -u peerunlock-test -o cat | grep -F 'trying IPv4 wildcard only'", timeout=startup)
    # The running service owns the IPv4 port. A second startup must detect
    # missing IPv6 first, then report the genuine collision on the IPv4 retry.
    collision = server.fail(
        "systemd-run --quiet --pipe --wait --uid=operator -p RestrictAddressFamilies=~AF_INET6 "
        f"{daemon} serve --direct-only --authorized-peer {client_id} 2>&1",
        timeout=startup,
    )
    assert "trying IPv4 wildcard only" in collision and "cannot bind UDP [0.0.0.0] port 61212" in collision, collision
    assert server.succeed(as_operator(daemon + " id")).strip() == server_id
    expect_pong(home_ping)
    expect_denied(revoked_ping)
    expect_unavailable(home_status)
    expect_status_denied(revoked_status)
    client.succeed(cli("unpair homeserver"))
    assert "unknown server 'homeserver'" in client.fail(cli(f"{ping} homeserver") + " 2>&1")
    expect_pong(f"{ping} {server_id}")

    # Explicit IPv6-only service must fail instead of keeping an implicit IPv4 socket.
    write_allowlist(client_id, listeners="--listen-address ::")
    server.succeed("systemctl --no-block restart peerunlock-test")
    server.wait_until_succeeds("systemctl is-failed --quiet peerunlock-test", timeout=startup)
    server.wait_until_succeeds("journalctl -b -u peerunlock-test -o cat | grep -F 'cannot bind UDP [::] port 61212'", timeout=startup)
    assert not server.succeed("ss -Hlun 'sport = :61212'").strip()

    # The guest owns this fixed port. Exercise both restricted addresses in one
    # daemon without the IPv6 restriction on the service tested above.
    server.succeed(
        "systemd-run --quiet --unit=peerunlock-dual --uid=operator "
        f"{daemon} serve --direct-only --authorized-peer {client_id} "
        "--listen-address 127.0.0.1 --listen-address ::1 --listen-port 4477"
    )
    server.wait_until_succeeds("journalctl -b -u peerunlock-dual -o cat | grep -F 'Bound UDP sockets:'", timeout=startup)
    sockets = server.succeed("ss -Hlun 'sport = :4477'").splitlines()
    assert sorted(line.split()[3] for line in sockets) == ["127.0.0.1:4477", "[::1]:4477"], sockets
    server.succeed("systemctl stop peerunlock-dual")
  '';
}
