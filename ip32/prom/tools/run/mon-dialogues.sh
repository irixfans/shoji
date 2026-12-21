#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin), M5_BUILD (the tools/build -w directory), QEMU_O2 (the bench QEMU).
# usage: mon-dialogues.sh SHOJI_DIR FWBIN [TAG_PREFIX [LETTERS]]   LETTERS picks dialogues, default abcdefgh
# Plays the command monitor's serial dialogues, mon-a to mon-h, and mon-i with a letter of its own, against FWBIN and the stock PROM through
# dlg.sh and prints one verdict per dialogue. Each starts at the menu, enters the monitor with 5, and
# expects the "> " prompt after every line. The build must let the password check through (that module is
# separate), or the run stops at "Option? 5". Exit 0 when every console is byte-identical to stock's.
set -u
shoji=$1; fw=$2; p=${3:-mon}
sel=${4:-abcdefgh}
want() { case $sel in *$1*) return 0 ;; esac; return 1; }
here=$(cd "$(dirname "$0")" && pwd)

A=(
  '?' 'help help' 'help version bogus' 'help ?' 'help hinv exit' '   help   version   '
  '!!' 'help exit' '!!' '' 'version' '!!'
)
B=(
  'help $console' 'help "$console"' "help 'version'" 'help "ver"sion' 'help \$console' 'help ver\ sion'
  'help "version' "help 'version" 'help ${console}' 'help "$console $console"' 'help a"b"c' 'help "a b" c'
  "help ''" 'help ""' "help '\$console'" 'help "\$console"' 'help \\' 'help a\ b' 'help \"x' 'help "a\"b"' "help '\\''"
)
C=(
  'help $nosuch' 'help ${nosuch}' 'help $' 'help $$' 'help $eaddr$eaddr$eaddr$eaddr$eaddr$eaddr$eaddr'
  'help $eaddr$eaddr$eaddr$eaddr$eaddr$eaddr$eaddr$eaddr'
  'help aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
  'help $eaddr' '!!' '!!'
)
E=( 'help checksum dump fill g p go play reboot get put' 'help .dump .g' 'help auto boot date hinv ls passwd off printenv' 'help resetenv resetpw setenv single unsetenv version init exit' )
F=( 'ls bogus' 'ls serial(0)' 'ls scsi(0)disk(1)rdisk(0)partition(8)' 'ls bogus serial(0)' )
# $1 = tag, rest = command lines
run() {
  local tag=$1; shift
  echo "== $p-$tag"
  local steps=("expect:Option? " "sendcr:5" "expect:> ") l
  for l in "$@"; do steps+=("sendcr:$l" "expect:> "); done
  TIMEOUT=${TIMEOUT:-300} DIFFLINES=${DIFFLINES:-40} "$here/dlg.sh" "$shoji" "$fw" "$p-$tag" -- "${steps[@]}"
}

rc=0
want a && { run a "${A[@]}" || rc=1; }
want b && { run b "${B[@]}" || rc=1; }
want c && { run c "${C[@]}" || rc=1; }
want d && {
echo "== $p-d"
# mon-d: exit returns to the menu; 5 again, then the saved line is the one typed after re-entry.
steps=("expect:Option? " "sendcr:5" "expect:> " "sendcr:version" "expect:> " "sendcr:exit" "expect:Option? " "sendcr:5"
       "expect:> " "sendcr:help exit" "expect:> " "sendcr:!!" "expect:> ")
TIMEOUT=${TIMEOUT:-300} DIFFLINES=${DIFFLINES:-40} "$here/dlg.sh" "$shoji" "$fw" "$p-d" -- "${steps[@]}" || rc=1
}
want e && { run e "${E[@]}" || rc=1; }
want f && { run f "${F[@]}" || rc=1; }
# mon-g: init restarts through the first stage and comes back to the menu.
want g && {
echo "== $p-g"
steps=("expect:Option? " "sendcr:5" "expect:> " "sendcr:version" "expect:> " "sendcr:init" "expect:Option? " "sendcr:5"
       "expect:> " "sendcr:help exit" "expect:> ")
TIMEOUT=${TIMEOUT:-400} DIFFLINES=${DIFFLINES:-40} "$here/dlg.sh" "$shoji" "$fw" "$p-g" -- "${steps[@]}" || rc=1
}
# mon-h: resetenv rewrites the flash while the model's flash is still busy from the last write, so stock reports a
# flash error. Whether ours does too depends on the time between the two flash accesses (see the notebook).
want h && {
echo "== $p-h"
steps=("expect:Option? " "sendcr:5" "expect:> " "sendcr:printenv console" "expect:> " "sendcr:resetenv" "expect:> "
       "sendcr:printenv console" "expect:> ")
TIMEOUT=${TIMEOUT:-300} DIFFLINES=${DIFFLINES:-40} "$here/dlg.sh" "$shoji" "$fw" "$p-h" -- "${steps[@]}" || rc=1
}
# mon-i (not in the default set): a range typed wrong makes dump read address 0x40 and take an exception. Both print
# the report and panic; the PC, RA and saved registers are the compiled code's own, so those lines are left out.
case $sel in *i*)
echo "== $p-i"
steps=("expect:Option? " "sendcr:5" "expect:> " "sendcr:dump -b 0xa0000000 0x40" "expect:PANIC")
TIMEOUT=${TIMEOUT:-300} "$here/dlg.sh" "$shoji" "$fw" "$p-i" -- "${steps[@]}" >/dev/null
d=${M5_RUN:?}/dlg/$p-i
drop() { grep -vE '^.{0,2}(Exception PC:|  (arg|tmp|sve):|  (gp|t8) )' "$1"; }
if diff <(drop $d/stock-console.log) <(drop $d/ours-console.log) >/dev/null && grep -q PANIC $d/ours-console.log; then
  echo "console identical apart from the PC, RA and saved registers"
else
  echo "console DIFFERS: $d"; rc=1
fi ;; esac
exit $rc
