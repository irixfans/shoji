#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU.
# usage: mon-dialogues.sh SHOJI_DIR FWBIN [TAG_PREFIX [LETTERS]]   LETTERS picks dialogues, default abcdefg
# Plays the command monitor's serial dialogues, mon-a to mon-g and mon-h, against FWBIN and the stock PROM through
# dlg.sh and prints one verdict per dialogue. Each starts at the menu, enters the monitor with 5, and
# expects the "> " prompt after every line. The build must let the password check through (that module is
# separate), or the run stops at "Option? 5". Exit 0 when every console is byte-identical to stock's.
set -u
shoji=$1; fw=$2; p=${3:-mon}
sel=${4:-abcdefg}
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
exit $rc
