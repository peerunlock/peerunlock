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

  # Evaluation and the store see only a literal, normalized filename.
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
  canAppend = initrd.enable && append && runtime == null && supportsAppend && safePath cfg.identityFile;
  covers = path: dest:
    let parent = "/" + lib.concatStringsSep "/" (lib.filter (c: c != "") (lib.splitString "/" dest));
    in parent == "/" || path == parent || lib.hasPrefix "${parent}/" path;
  # Account for relative names, repeated separators and dot components. A
  # parent traversal has no unambiguous meaning in the presence of symlinks.
  normalize = p: "/" + lib.concatStringsSep "/"
    (lib.filter (c: c != "" && c != ".") (lib.splitString "/" (toString p)));
  conflicts = dest:
    let
      name = normalize dest;
      overlaps = path: covers path name || covers name path;
    in builtins.elem ".." (lib.splitString "/" (toString dest))
      || lib.any overlaps [ appendedPath ("/.initrd-secrets" + appendedPath) ];
  # An administrator-selected directory which includes the seed would give
  # the stock recursive copier a second, independent route to its bytes.
  includesSource = dest: value:
    let src = if value == null then dest else toString value;
    in lib.hasPrefix "/" src && covers cfg.identityFile (normalize src);
  otherSecrets = initrd.secrets != {};
  baseImage = config.system.build.initialRamdisk;
  copyService = "initrd-nixos-copy-secrets.service";
  stockAppender = "${config.system.build.initialRamdiskSecretAppender}/bin/append-initrd-secrets";
  appender = pkgs.writeShellScript "peerunlock-append-initrd-identity" ''
    exec ${pkgs.python3}/bin/python3 -I ${./append-identity.py} \
      ${lib.escapeShellArg cfg.identityFile} ${lib.escapeShellArg (if otherSecrets then stockAppender else "")} "$@"
  '';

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
  # The stock Bootspec writer omits initrdSecrets when initrd.secrets is
  # empty. Compose its result, including each child's independently built
  # Bootspec, without introducing a dummy secret or replacing the stock copier.
  options.boot.bootspec.writer = mkOption {
    apply = writer: if !cfg.enable || !canAppend then writer else ''
      ${writer}
      spec="$out/${config.boot.bootspec.filename}"
      ${pkgs.buildPackages.jq}/bin/jq -e --arg appender ${appender} \
        --arg base "${baseImage}/${config.system.boot.loader.initrdFile}" \
        --arg stock ${lib.escapeShellArg (if otherSecrets then stockAppender else "")} '
        if (."org.nixos.bootspec.v1".initrd == $base)
          and ((."org.nixos.bootspec.v1".initrdSecrets // "") == $stock)
          and ((."org.nixos.extra-initrd.v1".paths // []) == [])
        then ."org.nixos.bootspec.v1".initrdSecrets = $appender
        else error("PeerUnlock: conflicting Bootspec initrd, appender or later archive") end
      ' "$spec" > "$spec.peerunlock"
      mv "$spec.peerunlock" "$spec"
      # kernel.nix also exposes a toplevel appender link. Keep both entry
      # points in agreement and refuse to displace a custom link or file.
      link="$out/append-initrd-secrets"
      ${lib.optionalString otherSecrets ''
        if [[ $(readlink "$link") != ${lib.escapeShellArg stockAppender} ]]; then
          echo "PeerUnlock: conflicting toplevel initrd appender" >&2
          exit 1
        fi
        rm "$link"
      ''}
      ln -sT ${appender} "$link"
    '';
  };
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
        singly linked 32-byte 0400 or 0600 server identity. All ancestors must
        be root-owned real directories without group or other write access.
        Opts into the systemd-boot installer appending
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
    listenPort = mkOption {
      type = types.port;
      default = 61212;
      description = "Local UDP port. Zero requests an automatically allocated port for each listener.";
    };
    listenAddresses = mkOption {
      # Check the literal form here. The daemon parses IPs and enforces address semantics.
      type = types.listOf (types.strMatching "([0-9]{1,3}[.]){3}[0-9]{1,3}|[0-9A-Fa-f]*:[0-9A-Fa-f:.]*");
      default = [ "0.0.0.0" "::" ];
      example = [ "192.0.2.10" "2001:db8::10" ];
      description = "Local UDP addresses, at most one per family. Use bare IP literals without ports, prefixes or zones.";
    };
    directOnly = mkOption {
      type = types.bool;
      default = false;
      description = "Accept direct connections only. The default supports public discovery, direct connections and relays.";
    };
    package = mkOption {
      type = types.package;
      default = pkgs.callPackage ../package.nix {
        name = "peerunlockd";
        buildIdentity = config._module.args.peerunlockBuildIdentity or "unknown";
      };
      defaultText = "peerunlockd built with the importing package set and available source identity";
      description = "Linux package providing bin/peerunlockd, built with the importing configuration's pkgs by default.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      (check (initrd.enable && pkgs.stdenv.hostPlatform.isLinux) "enable the Linux systemd initrd.")
      (check (initrd.systemd.package.withCryptsetup or false) "select an initrd systemd package with cryptsetup support.")
      (check initrd.systemd.network.enable "configure boot.initrd.systemd.network for the intended early-boot interface.")
      (check (cfg.listenAddresses != [] && lib.count (lib.hasInfix ":") cfg.listenAddresses <= 1
        && lib.count (ip: !lib.hasInfix ":" ip) cfg.listenAddresses <= 1)
        "listenAddresses must include at least one IP and at most one address per family.")
      (check (cfg.directOnly || initrd.services.resolved.enable)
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
      (check (!canAppend || !lib.any conflicts (lib.attrNames initrd.secrets))
        "boot.initrd.secrets destinations must be unambiguous and disjoint from the PeerUnlock identity.")
      (check (!canAppend || !lib.any lib.id (lib.mapAttrsToList includesSource initrd.secrets))
        "keep the identity source outside directories and files independently copied by boot.initrd.secrets.")
      (check (!canAppend || !lib.any (p: p.enable && p.target != null && conflicts p.target)
        initrd.systemd.storePaths)
        "initrd contents and storePaths targets must be disjoint from the PeerUnlock identity.")
      (check (!canAppend || (config.boot.bootspec.extensions."org.nixos.extra-initrd.v1".paths or []) == [])
        "identityFile cannot reserve its destination in a later bootloader-supplied initrd.")
      (check (runtime == null || (safePath runtime && lib.hasPrefix "/run/" runtime))
        "runtimeIdentityFile must name a literal, normalized initrd path below /run.")
      (check (runtime == null || !lib.any (covers runtime) (lib.attrNames initrd.secrets))
        "provision runtimeIdentityFile externally, outside boot.initrd.secrets.")
      (check (!lib.any (covers identity) (lib.attrNames initrd.systemd.contents))
        "the private identity must not come from boot.initrd.systemd.contents.")
    ];

    system.checks = lib.mkIf canAppend [
      (pkgs.runCommand "check-peerunlock-initrd-contents" {} ''
        ${pkgs.buildPackages.python3}/bin/python3 -I ${./check-initrd-contents.py} \
          ${baseImage}/${config.system.boot.loader.initrdFile} \
          ${lib.escapeShellArgs ([ (baseImage.compressorExecutableFunction pkgs.buildPackages) ] ++ initrd.prepend)}
        touch "$out"
      '')
    ];
    # Reject an invalid incoming source before ordinary switch/boot can prune
    # entries or call older appenders. The actual appender always validates
    # anew and writes only the bytes from its own validated read descriptor.
    system.preSwitchChecks.peerunlockIdentity = lib.mkIf canAppend ''
      case "$2" in boot|switch) ${appender} --check ;; esac
    '';
    boot.initrd.systemd.services.initrd-nixos-copy-secrets = lib.mkIf (canAppend && otherSecrets) {
      # The stock stage-1 cp follows symlinks. Mask the actual seed in its
      # mount namespace, including accesses through indirect aliases.
      serviceConfig.InaccessiblePaths = [ "-${appendedPath}" ];
    };
    boot.initrd.systemd.storePaths = [ daemon requester ];
    boot.initrd.systemd.services.peerunlock = lib.mkIf (canAppend || runtimeValid) {
      description = "PeerUnlock initrd password agent";
      wantedBy = [ "initrd.target" ];
      requires = [ sourceUnit ] ++ lib.optional (append && otherSecrets) copyService;
      after = [ sourceUnit "systemd-networkd.service" ]
        ++ lib.optional initrd.services.resolved.enable "systemd-resolved.service"
        ++ lib.optional (append && otherSecrets) copyService;
      before = [ "initrd-switch-root.target" "shutdown.target" ];
      conflicts = [ "initrd-switch-root.target" "shutdown.target" ];
      unitConfig = {
        DefaultDependencies = false;
        JobTimeoutSec = "30s";
        StartLimitIntervalSec = lib.mkDefault "60s";
        StartLimitBurst = lib.mkDefault 3;
      };
      serviceConfig = {
        Type = "exec";
        # resolved.nix supplies this tmpfiles rule. Apply just the resolver link
        # before binding, without waiting on local-fs.target via tmpfiles-setup.
        ExecStartPre = lib.mkIf (!cfg.directOnly)
          "${initrd.systemd.package}/bin/systemd-tmpfiles --create --prefix=/etc/resolv.conf";
        ExecStart = utils.escapeSystemdExecArgs (
          [ daemon "--identity-file" identity "serve" "--luks-uuid" uuidArg "--mapping" target "--systemd-cryptsetup" requester ]
          ++ lib.concatMap (id: [ "--authorized-peer" id ]) peers
          ++ [ "--listen-port" (toString cfg.listenPort) ]
          ++ lib.concatMap (ip: [ "--listen-address" ip ]) cfg.listenAddresses
          ++ lib.optional cfg.directOnly "--direct-only"
        );
        MemoryAccounting = lib.mkDefault true;
        MemoryMax = lib.mkDefault "64M";
        MemorySwapMax = lib.mkDefault 0;
        OOMPolicy = lib.mkDefault "kill";
        Restart = lib.mkDefault "on-abnormal";
        RestartSec = lib.mkDefault "5s";
        TimeoutStartSec = "30s";
        TimeoutStopSec = "4s";
        UMask = "0077";
        LimitCORE = 0;
        NoNewPrivileges = true;
      };
    };
  };
}
