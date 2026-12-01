# Sourced with Bash only in a qualification initrd or the offline reader test.
# Tab-separated metadata. Read counts and selected keys, never descriptor targets.
scalar() {
  value=NA
  if [[ -r $1 ]]; then IFS= read -r value < "$1" || value=NA; fi
}

hierarchy() {
  local path=$1 key value
  while :; do
    for key in cgroup.controllers cgroup.subtree_control memory.current memory.peak memory.low memory.min \
      memory.high memory.max memory.swap.current memory.swap.max memory.oom.group pids.current pids.max; do
      scalar "$path/$key"
      local relative=${path#"$cg"}
      printf 'limit\t%s\t%s\t%s\t%s\n' "$now" "${relative:-/}" "$key" "$value"
    done
    [[ $path != "$cg" ]] || break
    path=${path%/*}
  done
}

sample_group() {
  local dir=$1 name=$2 value key n rest pid inode current peak tasks rss=NA threads=NA fds=NA
  local anon=NA file=NA kernel=NA sock=NA
  scalar "$dir/memory.current"; current=$value
  scalar "$dir/memory.peak"; peak=$value
  scalar "$dir/pids.current"; tasks=$value
  if [[ -r $dir/memory.stat ]]; then
    while read -r key n rest; do
      case $key in anon) anon=$n;; file) file=$n;; kernel) kernel=$n;; sock) sock=$n;; esac
    done < "$dir/memory.stat"
  fi
  if [[ $name == peerunlock.service ]]; then
    # A cgroup can be reused or recreated at the same path. Identify actual
    # daemon processes separately from the production tmpfiles ExecStartPre.
    pid=NA
    while read -r n; do
      scalar "$proc/$n/comm"
      if [[ $value == peerunlockd ]]; then pid=$n; break; fi
    done < "$dir/cgroup.procs"
    if [[ $pid != NA ]]; then
      if [[ $pid != "$seen_pid" ]]; then
        seen_pid=$pid
        inode=$(stat -c %i "$dir") || inode=NA
        printf 'daemon\t%s\t%s\t%s\t%s\n' "$now" "${dir#"$cg"}" "$pid" "$inode"
        hierarchy "$dir"
        printf 'unit\t%s\tSystemState=%s\n' "$now" "$(systemctl show -P SystemState)"
        systemctl show peerunlock.service --all \
          -p ControlGroup,MainPID,InvocationID,FragmentPath,DropInPaths,Type,Restart,RestartUSec,NRestarts \
          -p StartLimitIntervalUSec,StartLimitBurst,StartLimitAction,FailureAction,OOMPolicy \
          -p MemoryAccounting,MemoryHigh,EffectiveMemoryHigh,MemoryMax,EffectiveMemoryMax,MemorySwapMax \
          -p StartupMemoryHigh,StartupMemoryMax,StartupMemorySwapMax,TasksMax,EffectiveTasksMax,LimitNOFILE,LimitCORE \
          -p TimeoutStartUSec,TimeoutStopUSec,JobTimeoutUSec,Before,After,Conflicts,Requires,WantedBy,KillMode,UMask,NoNewPrivileges |
          while IFS= read -r line; do printf 'unit\t%s\t%s\n' "$now" "$line"; done
      fi
      if [[ -r $proc/$pid/status ]]; then
        while read -r key n rest; do
          case $key in Threads:) threads=$n;; VmRSS:) rss=$n;; esac
        done < "$proc/$pid/status"
      fi
      if [[ -r $proc/$pid/fd && -x $proc/$pid/fd ]]; then
        local -a descriptors=("$proc/$pid/fd/"[0-9]*)
        if [[ -d $proc/$pid/fd ]]; then fds=${#descriptors[@]}; fi
      fi
    fi
    for key in memory.events memory.events.local; do
      value=NA
      if [[ -r $dir/$key ]]; then value=$(<"$dir/$key") || value=NA; fi
      printf 'events\t%s\t%s\t%s\t%s\n' "$now" "$key" "${value//$'\n'/,}" "$pid"
    done
  fi
  printf 'group\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$now" "$name" "$current" "$peak" "$anon" "$file" "$kernel" "$sock" "$tasks" "$rss" "$threads" "$fds"
}

sample() {
  local total=NA avail=NA swap=NA free=NA key n rest path name root_open=0 swap_open=0
  read -r now rest < "$proc/uptime"
  while read -r key n rest; do
    case $key in MemTotal:) total=$n;; MemAvailable:) avail=$n;; SwapTotal:) swap=$n;; SwapFree:) free=$n;; esac
  done < "$proc/meminfo"
  [[ ! -b $mapper/cryptroot ]] || root_open=1
  [[ ! -b $mapper/cryptswap ]] || swap_open=1
  printf 'guest\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$now" "$total" "$avail" "$swap" "$free" "$root_open" "$swap_open"
  for path in "$cg"/**/cgroup.procs; do
    path=${path%/*}; name=${path##*/}
    case $name in
      peerunlock.service|systemd-cryptsetup@cryptroot.service|systemd-cryptsetup@cryptswap.service|systemd-ask-password-console.service|systemd-networkd.service|systemd-resolved.service|systemd-udevd.service|systemd-journald.service|init.scope|fixture-resources.service)
        sample_group "$path" "$name" ;;
    esac
  done
}

observe() {
  [[ -f /etc/initrd-release ]] || return 1
  set +e  # A sampled process or cgroup can disappear between two reads.
  local cg=/sys/fs/cgroup proc=/proc mapper=/dev/mapper seen_pid='' now=0 i
  shopt -s nullglob globstar
  umask 077
  exec > /run/peerunlock-resources.tsv
  printf 'meta\tkernel\t%s\n' "$(uname -r)"
  printf 'meta\tcpus\t%s\n' "$(nproc --all)"
  printf 'meta\tsystemd\t%s\n' "$(systemctl show -P Version)"
  printf 'meta\tfilesystem\t%s\n' "$(stat -f -c %T "$cg")"
  printf 'meta\tboot_id\t%s\n' "$(<"$proc/sys/kernel/random/boot_id")"
  # Samples already written survive unit stop and initrd switch-root in /run.
  # Bound storage even if a human leaves a lab waiting at its prompt.
  trap 'exit 0' TERM INT
  for ((i=0; i<6000; i++)); do
    sample
    sleep 0.1
  done
  printf 'end\tsample limit reached\n'
}
