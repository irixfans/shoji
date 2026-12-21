#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin), M5_BUILD (the tools/build -w directory), QEMU_O2 (the bench QEMU), and dlg.sh
# beside this file (it comes with the command monitor module).
# usage: mem-dialogues.sh SHOJI_DIR FWBIN [TAG_PREFIX]
# Plays the two blocks of tests/console_memory_commands.txt against FWBIN and the stock PROM through dlg.sh and
# prints one verdict per block. Each starts at the menu, enters the monitor with 5 and expects the "> " prompt
# after every line, so the build must carry the command monitor and let the menu's fifth item and the password
# check through. Exit 0 when both consoles are byte-identical to stock's.
set -u
shoji=$1; fw=$2; p=${3:-mem}
here=$(cd "$(dirname "$0")" && pwd)
list=$shoji/ip32/prom/firmware/tests/console_memory_commands.txt

rc=0
for blk in 1 2; do
  lines=()
  b=1
  while IFS= read -r l; do
    case $l in
      '# --') b=2 ;;
      '#'* | '') ;;
      *) [ $b = $blk ] && lines+=("$l") ;;
    esac
  done < "$list"
  steps=("expect:Option? " "sendcr:5" "expect:> ")
  for l in "${lines[@]}"; do steps+=("sendcr:$l" "expect:> "); done
  echo "== $p-$blk"
  TIMEOUT=${TIMEOUT:-600} DIFFLINES=${DIFFLINES:-40} "$here/dlg.sh" "$shoji" "$fw" "$p-$blk" -- "${steps[@]}" || rc=1
done
exit $rc
