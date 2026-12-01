# Fixed paths in the disposable pressure boot. A partial sample fails the
# stage-2 assertion without holding up either cryptsetup job.
set -eu
test -f /etc/initrd-release
test -c /dev/virtio-ports/org.peerunlock.gate
read -r uptime _ < /proc/uptime
echo "$uptime $(systemctl show -P InvocationID peerunlock.service)"
for unit in peerunlock.service fixture-restart@pressure.service; do
  group=$(systemctl show -P ControlGroup "$unit")
  [[ $group == /*/"$unit" ]]
  cg=/sys/fs/cgroup$group
  test "$(<"$cg/memory.swap.max")" = 0
  shmem=missing
  while read -r key bytes; do
    if [[ $key == shmem ]]; then shmem=$bytes; break; fi
  done < "$cg/memory.stat"
  echo "$unit $shmem $(<"$cg/memory.current") $(<"$cg/memory.swap.current")"
  if [[ $unit == peerunlock.service ]]; then mib=56; else mib=8; fi
  [[ $shmem =~ ^[0-9]+$ ]] && (( shmem >= mib * 1048576 )) || exit 1
done
