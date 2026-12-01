# Opt-in only, shared between the installed measurement and manual network lab.
{ ... }: {
  boot.initrd.systemd.services.peerunlock.postStop = builtins.readFile ./service-stop-evidence.sh;
  boot.initrd.systemd.services.fixture-resources = {
    wantedBy = [ "initrd.target" ];
    before = [ "peerunlock.service" "initrd-switch-root.target" "shutdown.target" ];
    conflicts = [ "initrd-switch-root.target" "shutdown.target" ];
    unitConfig.DefaultDependencies = false;
    # Type=exec orders only the exec, never a sample or measurement success.
    serviceConfig.Type = "exec";
    serviceConfig.MemoryAccounting = true;
    script = builtins.readFile ./resource-observer.sh + "\nobserve\n";
  };
}
