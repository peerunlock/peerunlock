# Polled by the installed initrd console observer while the stock agent waits.
set -eu
diagnosis=$1
mapper=$2
unit=peerunlock.service
state=$(systemctl show --all -p ActiveState,SubState,Result,ExecMainCode,ExecMainStatus \
  -p MainPID,NRestarts,Job,InvocationID "$unit")
state=$'\n'"$state"$'\n'
# CLD_EXITED (1), status 1. A restart in backoff or a queued job fails this check.
for property in ActiveState=failed SubState=failed Result=exit-code ExecMainCode=1 ExecMainStatus=1 \
  MainPID=0 NRestarts=0 Job=; do
  [[ $state == *$'\n'"$property"$'\n'* ]]
done
[[ $state =~ $'\n'InvocationID=([0-9a-f]{32})$'\n' ]]
journalctl -b -q "_SYSTEMD_UNIT=$unit" "_SYSTEMD_INVOCATION_ID=${BASH_REMATCH[1]}" \
  --grep="^peerunlockd: $diagnosis" --no-pager > /dev/null
listeners=$(ss -Huan 'sport = :4477')
[[ -z $listeners && -d $mapper && ! -e $mapper/cryptroot && ! -e $mapper/cryptswap ]]
