#!/bin/sh
# usage: guest-patch.sh DISK.raw demand|boot|read   In the toolchain image, on a raw copy of the
# magnum spike's installed NT 4.0 disk. demand: a demand-start service plus a Run entry that
# starts it with `net start` at logon; boot: a boot-start driver; read: what the driver wrote.
set -eu
disk=$1 mode=$2
d=12320                       # first sector of D:, found in the partition table of the spike disk
img="$disk@@$((d * 512))"
export MTOOLS_SKIP_CHECK=1
work=$(mktemp -d "${TMPDIR:-/w}/gp.XXXXXX")
trap 'rm -rf "$work"' EXIT
hive() {                      # hive NAME SCRIPT: edit a hive in place, script on stdin
  mcopy -n -i "$img" "::winnt/system32/config/$1" "$work/$1"
  hivexsh -w "$work/$1"
  [ "$2" = ro ] || mcopy -o -i "$img" "$work/$1" "::winnt/system32/config/$1"
}
svc='\ControlSet001\Services'
case $mode in
read)
  printf 'cd %s\\w2smoke\nlsval\n' "$svc" | hive system ro ;;
demand|boot)
  mcopy -o -i "$img" /w/out/smoke/smoke.sys ::winnt/system32/drivers/w2smoke.sys
  if [ $mode = demand ]; then start=3 group=; else start=0 group='Group
string:Boot Bus Extender'; fi
  if printf 'cd %s\nls\n' "$svc" | hive system ro | grep -qx w2smoke; then
    printf 'cd %s\\w2smoke\ndel\ncommit\n' "$svc" | hive system rw
  fi
  printf 'cd %s\nadd w2smoke\ncd w2smoke\nsetval %d\nType\ndword:1\nStart\ndword:%d\nErrorControl\ndword:1\n%s\ncommit\n' \
    "$svc" "$([ $mode = demand ] && echo 3 || echo 4)" $start "$group" | hive system rw
  # the Run key starts the driver once someone has logged in (demand only)
  if [ $mode = demand ]; then
    printf 'cd \\Microsoft\\Windows\\CurrentVersion\\Run\nsetval 1\nw2smoke\nstring:cmd /k net start w2smoke\ncommit\n' | hive software rw
  fi ;;
esac
