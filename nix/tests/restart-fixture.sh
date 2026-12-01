# Only included in disposable, direct-address EFI qualification guests.
set -euo pipefail
test -f /etc/initrd-release
exec 3<> "${gate:?}"
exec > /run/fixture-restart-states
unit=peerunlock.service
record=/run/peerunlockd.attempt
phase=setup
resume_pid=
pinned_cgroup=
queue_state=unsampled

fixture_exit() {
  local rc=$1 extent
  if [[ -n $resume_pid ]]; then kill -CONT "$resume_pid" 2>/dev/null || :; fi
  if [[ -n $pinned_cgroup && $(</proc/self/mountinfo) == *" $pinned_cgroup "* ]]; then
    /bin/umount "$pinned_cgroup" || :
  fi
  if (( rc != 0 )); then
    extent=$(stat -c %s "$record" 2>/dev/null) || extent=unavailable
    printf 'failed %s status=%d history_bytes=%s recv_q=%s\n' \
      "$phase" "$rc" "$extent" "${queue_state:-unavailable}" >&3 || :
  fi
}
trap 'fixture_exit "$?"' EXIT
trap 'exit 1' INT TERM

# The driver can release the next predetermined step. No command or secret
# is accepted from the test port. The unit has a separate overall timeout.
gate_at() {
  phase=$1
  echo "$1" >&3
  local byte
  IFS= read -r -n 1 -t 100 byte <&3 && [[ $byte == x ]]
}

snapshot() {
  local t
  read -r t _ < /proc/uptime
  echo "$1 $t"
  systemctl show "$unit" -p MainPID -p InvocationID -p SubState -p Result -p NRestarts -p ExecMainStatus \
    -p ExecMainStartTimestampMonotonic -p ExecMainExitTimestampMonotonic -p ControlGroup -p RestartUSec \
    -p StartLimitIntervalUSec -p StartLimitBurst -p StartLimitAction -p FailureAction
}

abnormal() {
  phase=abnormal-stop
  systemctl kill --kill-whom=main --signal=KILL "$unit"
  pending signal
}

pending() {
  until [[ $(systemctl show -P SubState "$unit") == auto-restart ]]; do sleep 0.05; done
  test "$(systemctl show -P Result "$unit")" = "$1"
  last_exit=$(systemctl show -P ExecMainExitTimestampMonotonic "$unit")
  snapshot pending
}

check_pressure_guest() {
  test -c "$gate"
  test -c "$trace"
  [[ " $(</proc/cmdline) " == *" rd.systemd.wants=fixture-restart@pressure.service "* ]]
  test -b /dev/disk/by-id/virtio-root
  test "$(stat -f -c %T /run)" = tmpfs
  [[ $cg == /sys/fs/cgroup/*/peerunlock.service ]]
}

# Only this child joins the actual daemon's cgroup. Check the binary, manager
# and both kernel membership records before either fixed allocation.
charge_peer() (
  set -eu
  check_pressure_guest
  local main own parent max key kib available=0
  main=$(systemctl show -P MainPID "$unit")
  test "/proc/$main/exe" -ef "${daemon:?}"
  test "$(<"/proc/$main/cgroup")" = "0::${cg#/sys/fs/cgroup}"
  test "$(<"$cg/memory.max")" = 67108864
  test "$(<"$cg/memory.swap.max")" = 0
  test "$(<"$cg/memory.oom.group")" = 1
  # A tighter shared ancestor or an already exhausted guest invalidates this trial.
  parent=${cg%/*}
  while [[ $parent != /sys/fs/cgroup ]]; do
    max=$(<"$parent/memory.max")
    [[ $max == max ]] || (( max - $(<"$parent/memory.current") > 80 * 1048576 ))
    parent=${parent%/*}
  done
  while read -r key kib _; do
    if [[ $key == MemAvailable: ]]; then available=$kib; break; fi
  done < /proc/meminfo
  (( available > 128 * 1024 ))
  echo "$BASHPID" > "$cg/cgroup.procs"
  own=$(< /proc/self/cgroup)
  test "$own" = "0::${cg#/sys/fs/cgroup}"
  case $1 in
    oom)
      test "$main" = "$pid"
      echo "$BASHPID $own" > "$dir/allocator"
      exec dd if=/dev/zero of=/dev/null bs=80M count=1 status=none ;;
    hold)
      exec dd if=/dev/zero of="$dir/peer-pages" bs=1M count=56 status=none ;;
    *) exit 1 ;;
  esac
)

next_process() {
  local previous=$1 count=$2 pid started restarts
  phase=restart
  until pid=$(systemctl show -P MainPID "$unit") && [[ $pid != 0 && $pid != "$previous" ]] &&
    [[ -r /proc/$pid/comm && $(<"/proc/$pid/comm") == peerunlockd ]]; do sleep 0.1; done
  restarts=$(systemctl show -P NRestarts "$unit")
  phase="restart-count expected=$count observed=$restarts"
  test "$restarts" = "$count"
  started=$(systemctl show -P ExecMainStartTimestampMonotonic "$unit")
  phase="restart-delay exit_us=$last_exit start_us=$started"
  (( last_exit > 0 && started - last_exit >= 5000000 ))
  phase=restart-snapshot
  echo "exit_to_next_exec_us=$((started - last_exit))"
  snapshot restarted
}

# Wait for the host to open its end before emitting the first milestone.
until IFS= read -r -n 1 -t 1 byte <&3; do sleep 0.1; done
test "$byte" = x
gate_at ready
phase=check-policy
cg=/sys/fs/cgroup$(systemctl show -P ControlGroup "$unit")
test "$(<"$cg/memory.max")" = 67108864
test "$(<"$cg/memory.oom.group")" = 1
test "$(<"$cg/memory.swap.max")" = 0
test "$(systemctl show -P StartLimitAction "$unit")" = none
test "$(systemctl show -P FailureAction "$unit")" = none
# Use the same observed controls as the manual lab; the driver checks this
# snapshot after switch-root. The poweroff case uses the independent start trace.
(
  set +e
  cg=/sys/fs/cgroup proc=/proc mapper=/dev/mapper seen_pid= now=
  shopt -s nullglob globstar
  printf 'meta\tfilesystem\t%s\n' "$(stat -f -c %T "$cg")"
  sample
) > /run/fixture-policy.tsv
snapshot initial
pid=$(systemctl show -P MainPID "$unit")
inode=$(stat -c %i "$record")

case $1 in
  observe)
    # The driver holds an authenticated unlock CLI at its pre-submission prompt.
    abnormal
    next_process "$pid" 1
    test "$(stat -c %i:%s "$record")" = "$inode:8"
    gate_at reconnected
    # The client now holds a token for the fresh daemon. Freeze only the
    # verified publisher. Inspect its datagram receive queue size, never data.
    phase=freeze-publisher
    publisher=$(systemctl show -P MainPID systemd-cryptsetup@cryptroot.service)
    test "/proc/$publisher/exe" -ef "${requester:?}"
    resume_pid=$publisher
    kill -STOP "$publisher"
    until [[ $(<"/proc/$publisher/stat") == *") T "* ]]; do sleep 0.05; done
    sample_queue() {
      queue_state=$(/bin/ss -xanHpeO | /bin/fixture-publisher-queue "$publisher")
    }
    phase=initial-queue
    sample_queue
    test "$queue_state" = 0
    gate_at frozen
    phase=await-delivery
    # End before the daemon's 60 s observation deadline, while the result
    # can still be interrupted. Never release or resubmit another answer.
    deadline=$((SECONDS + 30))
    while :; do
      sample_queue
      if (( queue_state > 0 )); then break; fi
      (( SECONDS < deadline )) || exit 1
      sleep 0.05
    done
    bytes=$queue_state
    test "$(stat -c %i:%s "$record")" = "$inode:64"
    gate_at delivered
    pid=$(systemctl show -P MainPID "$unit")
    abnormal
    next_process "$pid" 2
    gate_at retired
    # The second old CLI has now tried the same consumed publication.
    phase=check-duplicate
    sample_queue
    test "$queue_state" = "$bytes"
    test "$(stat -c %i:%s "$record")" = "$inode:64"
    echo duplicate-checked >&3
    ;;
  pressure)
    dir=/run/fixture-pressure
    mkdir "$dir"  # At most once per boot.
    test ! -b /dev/mapper/cryptroot
    test ! -b /dev/mapper/cryptswap
    # A group OOM can kill ExecStopPost too. Keep this exact cgroup readable
    # by the sibling until it has collected the counters during restart backoff.
    phase=pin-victim-cgroup
    check_pressure_guest
    test "/proc/$pid/exe" -ef "$daemon"
    test "$(<"/proc/$pid/cgroup")" = "0::${cg#/sys/fs/cgroup}"
    invocation=$(systemctl show -P InvocationID "$unit")
    victim_inode=$(stat -c %i "$cg")
    echo "$invocation $pid $cg $victim_inode" > "$dir/victim"
    [[ $(</proc/self/mountinfo) != *" $cg "* && $(</proc/1/mountinfo) != *" $cg "* ]]
    pinned_cgroup=$cg
    /bin/mount --bind "$cg" "$cg"
    [[ $(</proc/1/mountinfo) == *" $cg "* ]]
    cat "$cg/memory.events.local" > "$dir/before"
    phase=service-oom
    charge_peer oom &
    job_pid=$!
    rc=0
    wait "$job_pid" || rc=$?
    test "$rc" = 137
    pending oom-kill
    phase=record-victim-stop
    test ! -e "/proc/$pid/exe"
    read -r allocator _ < "$dir/allocator"
    test ! -e "/proc/$allocator/exe"
    cat "$cg/memory.events.local" > "$dir/victim-events"
    cat "$cg/memory.peak" > "$dir/victim-peak"
    test "$(stat -c %i "$cg")" = "$victim_inode"
    phase=release-victim-cgroup
    /bin/umount "$pinned_cgroup"
    [[ $(</proc/1/mountinfo) != *" $cg "* ]]
    pinned_cgroup=
    # PID 1 may have tried to prune the empty leaf while it was a mount point.
    # Finish that removal in backoff so the next start gets fresh OOM counters.
    test "$(systemctl show -P SubState "$unit")" = auto-restart
    test "$(systemctl show -P InvocationID "$unit")" = "$invocation"
    if [[ $(stat -c %i "$cg" 2>/dev/null) == "$victim_inode" ]]; then
      rmdir -- "$cg" || [[ ! -e $cg ]]
    fi
    test ! -e "$cg"
    # The final manager snapshot must still identify the victim after cleanup.
    systemctl show "$unit" -p SubState -p InvocationID -p ExecMainPID \
      -p Result -p ExecMainCode -p ExecMainStatus > "$dir/victim-status"
    next_process "$pid" 1
    phase=restart-cgroup
    stat -c %i "$cg" > "$dir/restart-inode"
    test "$(<"$dir/restart-inode")" != "$victim_inode"
    phase=restart-history
    test "$(stat -c %i:%s "$record")" = "$inode:8"
    gate_at reconnected
    phase=charge-recovery-reserve
    cat "$cg/memory.events.local" > "$dir/restart-before"
    # Keep the daemon alive while both KDFs run. Leave room for its own
    # working set in the leaf and charge the balance in this fixture.
    charge_peer hold
    fixture_group=$(systemctl show -P ControlGroup fixture-restart@pressure.service)
    [[ $fixture_group == /*/fixture-restart@pressure.service ]]
    test "$(< /proc/self/cgroup)" = "0::$fixture_group"
    test "$(<"/sys/fs/cgroup$fixture_group/memory.swap.max")" = 0
    dd if=/dev/zero of="$dir/reserve-pages" bs=1M count=8 status=none
    for _ in {1..50}; do
      if /bin/fixture-reserve-sample > "$dir/sample"; then mv "$dir/sample" "$dir/charged"; break; fi
      sleep 0.1
    done
    test -s "$dir/charged"
    systemctl is-active --quiet systemd-ask-password-console.service
    test ! -b /dev/mapper/cryptroot
    echo charged >&3
    # Keep the fixture cgroup populated through both real attach operations.
    until [[ -s $dir/swap-open ]]; do sleep 0.05; done
    ;;
  limit)
    for count in 1 2; do
      abnormal
      next_process "$pid" "$count"
      pid=$(systemctl show -P MainPID "$unit")
    done
    abnormal
    until [[ $(systemctl show -P Result "$unit") == start-limit-hit ]]; do sleep 0.1; done
    test "$(systemctl show -P ActiveState "$unit")" = failed
    test "$(systemctl show -P MainPID "$unit")" = 0
    snapshot limited
    systemctl is-active --quiet systemd-ask-password-console.service
    gate_at limited
    ;;
  stop|switch|shutdown)
    if [[ $1 == switch ]]; then
      shopt -s nullglob
      asks=(/run/systemd/ask-password/ask.*)
      test "${#asks[@]}" = 1
    fi
    abnormal
    printf P > "${trace:?}"
    if [[ $1 == stop ]]; then
      systemctl stop "$unit"
      test "$(systemctl show -P ActiveState "$unit")" = inactive
      snapshot stopped
      printf T > "$trace"
      # Keep the guest locked past the configured restart timer.
      sleep 6
    fi
    if [[ $1 == shutdown ]]; then
      echo poweroff >&3
      systemctl --no-block poweroff
    else
      echo console >&3
      if [[ $1 == switch ]]; then
        until [[ ! -e ${asks[0]} ]]; do sleep 0.02; done
        test "$(systemctl show -P SubState "$unit")" = auto-restart
        printf C > "$trace"
        snapshot console-withdrawn
      fi
    fi
    ;;
  *) exit 1 ;;
esac
