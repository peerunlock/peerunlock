# Only compiled into the second generation of the installed EFI regression guest.
set -euo pipefail
test -f /etc/initrd-release
exec 3<> "${gate:?}"
exec > /run/fixture-restart-states
unit=peerunlock.service
record=/run/peerunlockd.attempt
phase=setup
resume_pid=
queue_state=unsampled

fixture_exit() {
  local rc=$1 extent
  if [[ -n $resume_pid ]]; then kill -CONT "$resume_pid" 2>/dev/null || :; fi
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
  until [[ $(systemctl show -P SubState "$unit") == auto-restart ]]; do sleep 0.05; done
  test "$(systemctl show -P Result "$unit")" = signal
  last_exit=$(systemctl show -P ExecMainExitTimestampMonotonic "$unit")
  snapshot pending
}

next_process() {
  local previous=$1 count=$2 pid started
  phase=restart
  until pid=$(systemctl show -P MainPID "$unit") && [[ $pid != 0 && $pid != "$previous" ]] &&
    [[ -r /proc/$pid/comm && $(<"/proc/$pid/comm") == peerunlockd ]]; do sleep 0.1; done
  test "$(systemctl show -P NRestarts "$unit")" = "$count"
  started=$(systemctl show -P ExecMainStartTimestampMonotonic "$unit")
  (( last_exit > 0 && started - last_exit >= 5000000 ))
  echo "exit_to_next_exec_us=$((started - last_exit))"
  snapshot restarted
}

# Wait for the host to open its end before emitting the first milestone.
until IFS= read -r -n 1 -t 1 byte <&3; do sleep 0.1; done
test "$byte" = x
gate_at ready
phase=check-policy
cg=/sys/fs/cgroup$(systemctl show -P ControlGroup "$unit")
test "$(<"$cg/memory.oom.group")" = 1
test "$(<"$cg/memory.swap.max")" = 0
test "$(systemctl show -P StartLimitAction "$unit")" = none
test "$(systemctl show -P FailureAction "$unit")" = none
echo "candidate $cg memory.max=$(<"$cg/memory.max") memory.high=$(<"$cg/memory.high") pids.max=$(<"$cg/pids.max")"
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
  limit)
    # Starts one bounded allocator in a sibling cgroup. Repeated signal deaths
    # exercise the real daemon's rate limit independently of that local OOM.
    systemctl start --no-block fixture-pressure.service
    for count in 1 2; do
      abnormal
      next_process "$pid" "$count"
      pid=$(systemctl show -P MainPID "$unit")
    done
    abnormal
    until [[ $(systemctl show -P Result "$unit") == start-limit-hit ]]; do sleep 0.1; done
    snapshot limited
    until [[ -s /run/fixture-pressure/recovered ]]; do sleep 0.1; done
    systemctl is-active --quiet fixture-pressure.service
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
