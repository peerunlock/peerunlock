# Read ss -xanHpeO on stdin for the verified, stopped cryptsetup PID in $1.
# Only a queue length or a fixed diagnostic leaves this reader.
result=
while read -r net _ queued _ address _ details; do
  [[ $net == u_dgr && $address =~ ^/run/systemd/ask-password/+sck\.[[:xdigit:]]+$ &&
     $details == *"pid=$1,"* ]] || continue
  if [[ -n $result ]]; then
    echo ambiguous-socket
    exit 1
  fi
  # Only the UNIX_DIAG_VFS netlink attribute produces this pair for a
  # pathname socket. The /proc/net/unix fallback can print a spurious zero.
  if [[ ! $details =~ [[:space:]]ino:[0-9]+[[:space:]]dev:[0-9]+/[0-9]+([[:space:]]|$) ]]; then
    result=missing-unix-diag
  elif [[ $queued =~ ^(0|[1-9][0-9]*)$ ]]; then
    result=$queued
  else
    result=invalid-queue
  fi
done
echo "${result:-missing-socket}"
[[ $result =~ ^[0-9]+$ ]]
