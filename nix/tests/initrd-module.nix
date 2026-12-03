{ pkgs, nixpkgs, module, peerunlockd, daemonOverride ? null }:

let
  inherit (pkgs) lib;
  uuid = "3270a759-c596-40ca-b7af-3ba9638a97d4";
  source = "/dev/disk/by-uuid/${uuid}";
  clients = {
    # Public Ed25519 test vectors (RFC 8032).
    laptop = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    spare = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
  };
  runtime = "/run/credentials/peerunlock.service/identity";
  valid = {
    enable = true;
    target = "cryptroot";
    authorizedPeers = clients;
    runtimeIdentityFile = runtime;
  } // lib.optionalAttrs (daemonOverride != null) { package = daemonOverride; };
  system = peer: extra: (nixpkgs.lib.nixosSystem {
    modules = [
      module
      {
        nixpkgs.pkgs = pkgs;
        system.stateVersion = "26.05";
        boot.loader.systemd-boot.enable = true;
        fileSystems."/" = { device = "/dev/mapper/cryptroot"; fsType = "ext4"; };
        boot.initrd = {
          # Keep images directly comparable and independently listable.
          prepend = lib.mkForce [];
          compressor = "gzip";
          systemd.network.enable = true;
          luks.devices.cryptroot = {
            device = source;
            allowDiscards = true;
            bypassWorkqueues = true;
            crypttabExtraOpts = [ "x-systemd.device-timeout=25s" "x-initrd.attach" "tries=3" "password-cache=read-only" ];
          };
          services.peerunlock = peer;
        };
      }
      extra
    ];
  }).config;
  enabled = system valid {
    boot.initrd.systemd.services.peerunlock.serviceConfig.LoadCredential = "identity:peerunlock.identity";
  };
  disabled = system {} {};
  initrd = enabled.boot.initrd.systemd;
  cfg = enabled.boot.initrd.services.peerunlock;
  service = initrd.services.peerunlock;
  requester = "${initrd.package}/bin/.systemd-cryptsetup-wrapped";
  launcher = "${initrd.package}/bin/systemd-cryptsetup";
  daemon = "${cfg.package}/bin/peerunlockd";
  appended = valid // { runtimeIdentityFile = null; identityFile = "/etc/fixture/identity"; };
  withAppend = system appended {};
  unrelated = { "/etc/fixture-directory" = "/var/lib/fixture"; };
  withBoth = system appended { boot.initrd.secrets = unrelated; };
  unsafeLoader = { boot.loader.supportsInitrdSecrets = lib.mkForce false; };
  failed = c: lib.filter (a: !a.assertion) c.assertions;
  rejected = c: lib.any (a: lib.hasPrefix "boot.initrd.services.peerunlock:" a.message) (failed c);
  deviceUnit = "dev-disk-by\\x2duuid-" + lib.replaceStrings ["-"] ["\\x2d"] uuid + ".device";
  options = "x-initrd.attach,tries=3,password-cache=read-only,discard,no-read-workqueue,no-write-workqueue";
  enabledImage = enabled.system.build.initialRamdisk;
  disabledImage = disabled.system.build.initialRamdisk;
  # Evaluation only. Catch accidental use of pkgs.systemd or the flake package.
  otherSystemd = pkgs.systemd.overrideAttrs { pname = "peerunlock-fixture-systemd"; };
  adminPolicy = {
    unitConfig = { StartLimitIntervalSec = "2min"; StartLimitBurst = 2; };
    serviceConfig = {
      MemoryAccounting = false;
      MemoryMax = "infinity";
      MemorySwapMax = "1M";
      OOMPolicy = "stop";
      Restart = "no";
      RestartSec = "8s";
    };
  };
  override = system (valid // { package = pkgs.hello; listenPort = 0; listenAddresses = [ "127.0.0.1" "::1" ]; directOnly = true; }) {
    boot.initrd.systemd.package = otherSystemd;
    boot.initrd.systemd.services.peerunlock = adminPolicy;
  };
  overrideArgs = lib.splitString " " override.boot.initrd.systemd.services.peerunlock.serviceConfig.ExecStart;
  withAddresses = listenAddresses: system (valid // { inherit listenAddresses; }) {};
in
assert !(disabled.boot.initrd.systemd.services ? peerunlock);
assert !(enabled.systemd.services ? peerunlock);
assert lib.assertMsg (failed enabled == []) (lib.concatMapStringsSep "\n" (a: a.message) (failed enabled));
assert !rejected withAppend;
assert !lib.any (lib.hasPrefix "/.initrd-secrets/") (lib.attrNames withAppend.boot.initrd.systemd.contents);
assert withAppend.boot.initrd.secrets == {};
assert !(builtins.elem "initrd-nixos-copy-secrets.service" withAppend.boot.initrd.systemd.services.peerunlock.requires);
assert !rejected withBoth && withBoth.boot.initrd.secrets == unrelated;
assert builtins.elem "initrd-nixos-copy-secrets.service" withBoth.boot.initrd.systemd.services.peerunlock.requires;
assert withBoth.boot.initrd.systemd.services.initrd-nixos-copy-secrets.serviceConfig.InaccessiblePaths
  == [ "-/etc/peerunlock/identity" ];
assert enabled.boot.initrd.secrets == {};
assert (system appended unsafeLoader).boot.initrd.secrets == {};
# Exercise option type checking with a public source file, never an identity.
assert !(builtins.tryEval (system (appended // {
  identityFile = ./initrd-module.nix;
}) {}).boot.initrd.services.peerunlock.identityFile).success;
assert !(builtins.tryEval (system (valid // {
  authorizedPeers.laptop = "malformed";
}) {}).boot.initrd.services.peerunlock.authorizedPeers.laptop).success;
assert lib.all rejected [
  (withAddresses [])
  (withAddresses [ "::1" "::1" ])
  (withAddresses [ "0.0.0.0" "127.0.0.1" ])
  (system (valid // { target = null; }) {})
  (system (valid // { target = "unknown"; }) {})
  (system (valid // { authorizedPeers = {}; }) {})
  (system (valid // { authorizedPeers = clients // { extra = clients.spare; }; }) {})
  (system (valid // { runtimeIdentityFile = null; }) {})
  (system (valid // { runtimeIdentityFile = "/nix/store/fixture"; }) {})
  (system (appended // { runtimeIdentityFile = runtime; }) {})
  (system appended unsafeLoader)
  (system (appended // { identityFile = "/nix/store/fixture"; }) {})
  (system (appended // { identityFile = "/etc/../nix/store/fixture"; }) {})
  (system (appended // { identityFile = "${pkgs.hello}/fixture"; }) {})
  (system appended { boot.initrd.systemd.contents."/etc/peerunlock/identity/file".text = "public"; })
  (system appended { boot.initrd.systemd.contents."/alias" = {
    target = "/etc/peerunlock"; text = "public";
  }; })
  (system appended { boot.initrd.systemd.storePaths = [ {
    target = "/.initrd-secrets/etc/peerunlock/identity"; source = pkgs.hello;
  } ]; })
  (system appended { boot.bootspec.extensions."org.nixos.extra-initrd.v1".paths = [ "other.img" ]; })
  (system appended { boot.initrd.secrets."/run/other" = "/etc/fixture"; })
  (system appended { boot.initrd.secrets."/etc/fixture/identity" = null; })
  (system valid { boot.initrd.secrets.${runtime} = "/etc/fixture/identity"; })
  (system valid { boot.initrd.luks.devices.duplicate.device = "UUID=${uuid}"; })
  (system valid { boot.initrd.luks.devices.cryptroot.device = lib.mkForce "/dev/vdb"; })
  (system valid { boot.initrd.luks.devices.cryptroot.keyFile = "/etc/key"; })
  (system valid { boot.initrd.luks.devices.cryptroot.header = "/etc/header"; })
  (system valid { boot.initrd.luks.devices.cryptroot.crypttabExtraOpts = [ "verify" ]; })
  (system valid { boot.initrd.systemd.network.enable = lib.mkForce false; })
];
assert lib.all (dest: rejected (system appended { boot.initrd.secrets.${dest} = "/etc/fixture"; }))
  [ "/" "/etc" "/etc/peerunlock" "/etc/peerunlock/identity" "etc//peerunlock/./identity/child"
    "/elsewhere/../etc/peerunlock/identity" "/.initrd-secrets/etc/peerunlock" ];
assert builtins.elem (builtins.toJSON "${pkgs.hello}/bin/peerunlockd") overrideArgs;
assert builtins.elem (builtins.toJSON "${otherSystemd}/bin/.systemd-cryptsetup-wrapped") overrideArgs;
assert lib.hasSuffix (lib.concatStringsSep " " (map builtins.toJSON
  [ "--listen-port" "0" "--listen-address" "127.0.0.1" "--listen-address" "::1" "--direct-only" ]))
  override.boot.initrd.systemd.services.peerunlock.serviceConfig.ExecStart;
assert lib.attrsets.matchAttrs adminPolicy override.boot.initrd.systemd.services.peerunlock;
assert lib.all (ip: !(builtins.tryEval (builtins.deepSeq
  (withAddresses [ ip ]).boot.initrd.services.peerunlock.listenAddresses true)).success)
  [ "host" "[::1]" "fe80::1%eth0" "192.0.2.1/24" ];
assert cfg.listenPort == 61212 && cfg.listenAddresses == [ "0.0.0.0" "::" ] && !cfg.directOnly;
assert cfg.package.outPath == (if daemonOverride == null then peerunlockd else daemonOverride).outPath;
assert !(enabled.system.preSwitchChecks ? peerunlockIdentity);
assert service.unitConfig.DefaultDependencies == false;
assert builtins.elem "systemd-networkd.service" service.after && builtins.elem "systemd-resolved.service" service.after;
assert service.wantedBy == [ "initrd.target" ] && service.requiredBy == [];
assert service.requires == [ deviceUnit ] && builtins.elem deviceUnit service.after;
assert lib.all (u: builtins.elem u service.before && builtins.elem u service.conflicts)
  [ "initrd-switch-root.target" "shutdown.target" ];
assert !builtins.any (u: lib.hasPrefix "systemd-cryptsetup@" u || u == "network-online.target") service.after;
assert service.unitConfig.JobTimeoutSec == "30s" && service.serviceConfig.TimeoutStartSec == "30s";
assert service.serviceConfig.TimeoutStopSec == "4s";
assert service.unitConfig.StartLimitIntervalSec == "60s" && service.unitConfig.StartLimitBurst == 3;
assert service.serviceConfig.Restart == "on-abnormal" && service.serviceConfig.RestartSec == "5s";
assert service.serviceConfig.MemoryAccounting && service.serviceConfig.MemoryMax == "64M";
assert service.serviceConfig.MemorySwapMax == 0 && service.serviceConfig.OOMPolicy == "kill";
assert lib.all (k: !(builtins.hasAttr k service.serviceConfig))
  [ "StartupMemoryMax" "StartupMemorySwapMax" "StartupMemoryHigh" "MemoryHigh" "RuntimeDirectory" ];
pkgs.runCommand "peerunlock-initrd-module" {
  nativeBuildInputs = [ pkgs.binutils pkgs.cpio pkgs.gzip pkgs.patchelf pkgs.python3 ];
  APPEND_IDENTITY = ../modules/append-identity.py;
  CHECK_INITRD_CONTENTS = ../modules/check-initrd-contents.py;
  passthru = { inherit enabledImage disabledImage; };
} ''
  set -euo pipefail
  python3 -B ${./provisioning.py}
  # Run the actual target package's generator on the module-produced crypttab.
  mkdir normal early late runtime
  export SYSTEMD_IN_INITRD=1 SYSTEMD_PROC_CMDLINE='rd.luks=1'
  export SYSTEMD_CRYPTTAB=${initrd.contents."/etc/crypttab".source}
  export RUNTIME_DIRECTORY="$PWD/runtime"
  ${initrd.package}/lib/systemd/system-generators/systemd-cryptsetup-generator "$PWD/normal" "$PWD/early" "$PWD/late"

  gzip -dc ${enabledImage}/initrd | cpio --quiet -it > members
  gzip -dc ${enabledImage}/initrd | cpio --quiet -i --to-stdout \
    '${lib.removePrefix "/" daemon}' '.${daemon}' > packed-daemon
  cmp packed-daemon ${daemon}
  python3 - <<'PY'
  from pathlib import Path
  import shlex
  import subprocess

  def command(unit):
      line, = [s for s in unit.read_text().splitlines() if s.startswith("ExecStart=")]
      return shlex.split(line.removeprefix("ExecStart="))

  units = Path("${initrd.contents."/etc/systemd/system".source}")
  assert (units / "initrd.target.wants/peerunlock.service").is_file()
  assert (units / "systemd-ask-password-console.path").is_file()
  generated = Path("normal/systemd-cryptsetup@cryptroot.service")
  assert "peerunlock" not in "\n".join(s for s in generated.read_text().splitlines() if s.startswith(("Requires=", "After=")))
  assert command(generated) == [
      "${launcher}", "attach", "cryptroot", "${source}", "-", "${options}"]
  assert b"${requester}" in Path("${launcher}").read_bytes()
  assert command(units / "peerunlock.service") == [
      "${daemon}", "--identity-file", "${runtime}", "serve", "--luks-uuid", "${uuid}",
      "--mapping", "cryptroot", "--systemd-cryptsetup", "${requester}",
      "--authorized-peer", "${clients.laptop}", "--authorized-peer", "${clients.spare}",
      "--listen-port", "61212", "--listen-address", "0.0.0.0", "--listen-address", "::"]
  files = {"/" + str(Path(p)) for p in Path("members").read_text().splitlines()}
  for path in ["${daemon}", "${launcher}", "${requester}",
               "${initrd.package}/lib/systemd/systemd-resolved",
               "${initrd.package}/lib/systemd/systemd-networkd"]:
      assert path in files, path
  headers = subprocess.check_output(["readelf", "-lW", "packed-daemon"], text=True)
  dynamic = subprocess.check_output(["readelf", "-dW", "packed-daemon"], text=True)
  interp = any(line.split()[:1] == ["INTERP"] for line in headers.splitlines())
  if ${if daemonOverride == null then "True" else "False"}:
      assert not interp and "(NEEDED)" not in dynamic, (headers, dynamic)
  elif interp or "(NEEDED)" in dynamic:
      assert interp and "(NEEDED)" in dynamic, (headers, dynamic)
      loader = subprocess.check_output(["patchelf", "--print-interpreter", "${daemon}"], text=True).strip()
      assert loader in files
      libraries = subprocess.check_output([loader, "--list", "${daemon}"], text=True)
      for line in libraries.splitlines():
          if " => " in line:
              library = line.split(" => ", 1)[1].split()[0]
              assert library in files and str(Path(library).resolve()) in files, library
  assert "${runtime}" not in files
  PY

  mkdir "$out"
  stat -Lc '%s' ${daemon} > "$out/daemon-bytes"
  stat -Lc '%s' ${enabledImage}/initrd > "$out/enabled-initrd-bytes"
  stat -Lc '%s' ${disabledImage}/initrd > "$out/disabled-initrd-bytes"
''
