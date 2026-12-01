# Installed qualification and measurement images only. Read the kernel's final
# counters while ExecStopPost still belongs to this invocation's cgroup.
set -eu
[[ $(</proc/cmdline) != *rd.systemd.mask=fixture-resources.service* ]] || exit 0
cg=/sys/fs/cgroup$(systemctl show -P ControlGroup peerunlock.service)
[[ $cg == */peerunlock.service ]]
out=/run/fixture-peer-stops/${INVOCATION_ID:?}
mkdir -p "$out"
cat "$cg/memory.events.local" > "$out/events"
cat "$cg/memory.events" > "$out/tree-events"
cat "$cg/memory.peak" > "$out/peak"
echo "$SERVICE_RESULT ${EXIT_CODE:-none} ${EXIT_STATUS:-none}" > "$out/result"
