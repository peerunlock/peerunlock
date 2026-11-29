{ config, lib, pkgs, utils, ... }:

let
  inherit (lib) mkOption types;
  cfg = config.boot.initrd.services.peerunlock;
  initrd = config.boot.initrd;
  devices = initrd.luks.devices;
  target = if cfg.target == null then "" else cfg.target;
  device = devices.${target} or null;
  uuidPattern = "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";
  deviceUuid = d:
    let match = builtins.match "(/dev/disk/by-uuid/|UUID=)(${uuidPattern})" d.device;
    in if match == null then null else builtins.elemAt match 1;
  uuid = if device == null then null else deviceUuid device;
  # Keep error paths evaluable so NixOS can present the relevant assertion.
  uuidArg = if uuid == null then "" else uuid;
  sourceUnit = "${utils.escapeSystemdPath "/dev/disk/by-uuid/${uuidArg}"}.device";
  requester = "${initrd.systemd.package}/bin/.systemd-cryptsetup-wrapped";
  daemon = "${cfg.package}/bin/peerunlockd";
  peers = lib.attrValues cfg.authorizedPeers;

  # stage-1.nix interpolates the source into its installer shell script.
  # Only accept literal, normalized names without shell/unit metacharacters.
  safePath = p: p != null && !builtins.hasContext p
    && builtins.match "(/[a-zA-Z0-9_.-]+)+" p != null
    && lib.all (c: c != "." && c != "..") (lib.splitString "/" p)
    && p != builtins.storeDir && !lib.hasPrefix "${builtins.storeDir}/" p;
  appendedPath = "/etc/peerunlock/identity";
  append = cfg.identityFile != null;
  runtime = cfg.runtimeIdentityFile;
  runtimeValid = !append && safePath runtime && lib.hasPrefix "/run/" runtime;
  identity = if runtimeValid then runtime else appendedPath;
  supportsAppend = config.boot.loader.supportsInitrdSecrets
    && config.boot.loader.systemd-boot.enable && config.system.boot.loader.id == "systemd-boot";
  canAppend = append && runtime == null && supportsAppend && safePath cfg.identityFile;
  covers = path: dest:
    let parent = "/" + lib.concatStringsSep "/" (lib.filter (c: c != "") (lib.splitString "/" dest));
    in parent == "/" || path == parent || lib.hasPrefix "${parent}/" path;
  appendSource = initrd.secrets.${appendedPath} or null;
  copyService = "initrd-nixos-copy-secrets.service";

  # Match the options that luksroot.nix will actually emit, including duplicates
  # introduced by combining crypttabExtraOpts with the typed SSD settings.
  opts = if device == null then [] else
    lib.concatMap (lib.splitString ",") device.crypttabExtraOpts
    ++ lib.optional device.allowDiscards "discard"
    ++ lib.optionals device.bypassWorkqueues [ "no-read-workqueue" "no-write-workqueue" ];
  optKeys = map (s: builtins.head (lib.splitString "=" s)) opts;
  supported = s:
    builtins.elem s [ "luks" "noauto" "discard" "no-read-workqueue" "no-write-workqueue" "x-initrd.attach" ]
    || builtins.match "tries=[0-9]{1,3}|(timeout|x-systemd[.]device-timeout)=[0-9]{1,9}s?" s != null
    || s == "password-cache=read-only"
    || builtins.match "password-cache=(yes|true|on|1|y|t|no|false|off|0|n|f)" (lib.toLower s) != null
       && lib.hasPrefix "password-cache=" s;

  check = assertion: message: { inherit assertion; message = "boot.initrd.services.peerunlock: ${message}"; };
in {
  options.boot.initrd.services.peerunlock = {
    enable = lib.mkEnableOption "the PeerUnlock password agent for one initrd LUKS2 device";
    target = mkOption {
      type = types.nullOr (types.strMatching "[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}");
      default = null;
      example = "cryptroot";
      description = "Name of the boot.initrd.luks.devices entry with a canonical lowercase LUKS UUID.";
    };
    authorizedPeers = mkOption {
      type = types.attrsOf (types.strMatching "[0-9a-f]{64}");
      default = {};
      description = "Independently verified client public IDs in canonical hex, keyed by administrative label.";
    };
    identityFile = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "/etc/peerunlock/identity";
      description = ''
        Quoted absolute filename on the installation host for a dedicated root-owned
        0400 or 0600 server identity. Opts into the systemd-boot installer appending
        plaintext to an ordinary initrd. Restrict access to the installed ESP
        and boot files, including mount-wide file and directory masks on VFAT.
        Use runtimeIdentityFile for signed images.
      '';
    };
    runtimeIdentityFile = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "/run/credentials/peerunlock.service/identity";
      description = ''
        Pre-provisioned root-only identity under /run in the initrd. Supply and
        order the external producer, or use the unit's systemd credential directory.
        Mutually exclusive with identityFile.
      '';
    };
    directBind = mkOption {
      # Use POSIX bracket expressions for the literal '[' and ']' around IPv6.
      type = types.nullOr (types.strMatching "([0-9.]+|[[][0-9a-fA-F:]+[]]):[0-9]{1,5}");
      default = null;
      example = "192.0.2.1:4477";
      description = "Optional numeric IP:port for isolated direct-only operation. The daemon validates the socket address.";
    };
    package = mkOption {
      type = types.package;
      default = pkgs.callPackage ../package.nix { name = "peerunlockd"; };
      defaultText = lib.literalExpression ''pkgs.callPackage ../package.nix { name = "peerunlockd"; }'';
      description = "Linux package providing bin/peerunlockd, built with the importing configuration's pkgs by default.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      (check (initrd.enable && pkgs.stdenv.hostPlatform.isLinux) "enable the Linux systemd initrd.")
      (check (initrd.systemd.package.withCryptsetup or false) "select an initrd systemd package with cryptsetup support.")
      (check initrd.systemd.network.enable "configure boot.initrd.systemd.network for the intended early-boot interface.")
      (check (cfg.directBind != null || initrd.services.resolved.enable)
        "enable boot.initrd.services.resolved for production DNS discovery and relay addressing.")
      (check (device != null) "select an existing boot.initrd.luks.devices entry with target.")
      (check (device == null || uuid != null) "select a device specified by /dev/disk/by-uuid/<lowercase UUID> or UUID=<lowercase UUID>.")
      (check (uuid == null || lib.count (d: deviceUuid d == uuid) (lib.attrValues devices) == 1)
        "the selected UUID must identify exactly one configured mapping.")
      (check (device == null || (device.header == null && device.keyFile == null && !device.tryEmptyPassphrase
        && device.keyFileOffset == null && device.keyFileSize == null && device.keyFileTimeout == null))
        "the selected target requires an attached LUKS2 header and ordinary password-agent acquisition.")
      (check (lib.all supported opts && optKeys == lib.unique optKeys)
        "the selected target has unsupported or duplicate crypttab options. See docs/NIXOS.md.")
      (check (peers != [] && peers == lib.unique peers) "supply at least one client, with a distinct public ID per label.")
      (check (append != (runtime != null)) "set exactly one of identityFile and runtimeIdentityFile.")
      (check (!append || (safePath cfg.identityFile && supportsAppend))
        "identityFile requires a quoted non-store filename and systemd-boot with append support. For UKIs or signed initrds use runtimeIdentityFile.")
      (check (!canAppend || (builtins.isString appendSource
        && safePath appendSource && appendSource == cfg.identityFile))
        "keep the module-managed identity filename in boot.initrd.secrets.")
      (check (runtime == null || (safePath runtime && lib.hasPrefix "/run/" runtime))
        "runtimeIdentityFile must name a literal, normalized initrd path below /run.")
      (check (runtime == null || !lib.any (covers runtime) (lib.attrNames initrd.secrets))
        "provision runtimeIdentityFile externally, outside boot.initrd.secrets.")
      (check (!lib.any (covers identity) (lib.attrNames initrd.systemd.contents))
        "the private identity must not come from boot.initrd.systemd.contents.")
    ];

    # Never even define a fallback store input when assertions are bypassed by
    # evaluating system.build.initialRamdisk directly.
    boot.initrd.secrets = lib.mkIf canAppend { ${appendedPath} = cfg.identityFile; };
    # The NixOS oneshot has finished copying this member to its final stage-1
    # location. Keep that file for daemon restarts until switch-root.
    boot.initrd.systemd.services.initrd-nixos-copy-secrets = lib.mkIf canAppend {
      serviceConfig.ExecStartPost = "/bin/rm -f -- /.initrd-secrets${appendedPath}";
    };
    boot.initrd.systemd.storePaths = [ daemon requester ];
    boot.initrd.systemd.services.peerunlock = lib.mkIf (canAppend || runtimeValid) {
      description = "PeerUnlock initrd password agent";
      wantedBy = [ "initrd.target" ];
      requires = [ sourceUnit ] ++ lib.optional append copyService;
      after = [ sourceUnit "systemd-networkd.service" ]
        ++ lib.optional initrd.services.resolved.enable "systemd-resolved.service"
        ++ lib.optional append copyService;
      before = [ "initrd-switch-root.target" "shutdown.target" ];
      conflicts = [ "initrd-switch-root.target" "shutdown.target" ];
      unitConfig = {
        DefaultDependencies = false;
        JobTimeoutSec = "30s";
      };
      serviceConfig = {
        Type = "exec";
        # resolved.nix supplies this tmpfiles rule. Apply just the resolver link
        # before binding, without waiting on local-fs.target via tmpfiles-setup.
        ExecStartPre = lib.mkIf (cfg.directBind == null)
          "${initrd.systemd.package}/bin/systemd-tmpfiles --create --prefix=/etc/resolv.conf";
        ExecStart = utils.escapeSystemdExecArgs (
          [ daemon "--identity-file" identity "serve" "--luks-uuid" uuidArg "--mapping" target "--systemd-cryptsetup" requester ]
          ++ lib.concatMap (id: [ "--authorized-peer" id ]) peers
          ++ lib.optionals (cfg.directBind != null) [ "--direct-bind" cfg.directBind ]
        );
        Restart = "no";
        TimeoutStartSec = "30s";
        TimeoutStopSec = "4s";
        UMask = "0077";
        LimitCORE = 0;
        NoNewPrivileges = true;
      };
    };
  };
}
