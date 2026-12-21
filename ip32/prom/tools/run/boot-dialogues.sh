#!/bin/bash
# Needs M5_RUN (unpack/, a scratch directory), M5_BUILD (the tools/build -w directory), QEMU_O2 (the bench QEMU).
# usage: boot-dialogues.sh SHOJI_DIR FWBIN [TAG_PREFIX [SCENARIO...]]
# Plays the serial dialogues of Start System, boot, single, go and ls against FWBIN and the stock PROM and prints
# one verdict per scenario: boot-opts, boot-load, single, go, cand and auto (auto-esc is the Esc variant of auto).
# Each scenario packs the stock first stages with FWBIN (ours) and with the stock firmware (stock), the same
# boot variables in both (console=d, plus AutoLoad=Yes for auto), and plays the same steps on QEMU's o2 through
# dialog.sh. The build must have the boot loader, the hardware inventory, the command monitor, the text prompts and
# the password check rebuilt, or the run stops at a stub. Leave TIMEOUT at its 300 seconds: the stock PROM's
# menu-item-1 dialogue takes longer than 100.
# Exit 0 when every console is byte-identical to stock's.
set -u
shoji=$1; fw=$2; shift 2
p=boot; [ $# -gt 0 ] && { p=$1; shift; }
SELECT=("$@")
here=$(cd "$(dirname "$0")" && pwd)
S=${M5_RUN:?directory holding unpack/}
O=${M5_BUILD:?the tools/build -w directory}/out/fw
BOOT_VARS='OSLoadPartition=bogus(0);other(1) OSLoadFilename=unix;vmunix OSLoader=sash SystemPartition=sys(0)'
MON=("expect:Option? " "sendcr:5" "expect:> ")

# $1 = tag, $2 = AutoLoad value, $3 = extra variables, rest = steps
play() {
  local tag=$1 auto=$2 vars=$3; shift 3
  local out=$S/dlg/$p-$tag e envs=()
  rm -rf "$out"; mkdir -p "$out"
  for e in $vars; do envs+=(--env "$e"); done
  python3 "$shoji/tools/pack/pack.py" "$S/unpack/ip32prom.image.prom.json" "$out/stock.bin" \
    --env console=d --env AutoLoad="$auto" "${envs[@]}" >/dev/null || return 2
  python3 "$shoji/tools/pack/pack.py" "$S/unpack/ip32prom.image.prom.json" "$out/ours.bin" \
    --replace sloader="$O/sloader/sloader.bin" --replace post1="$O/post1/post1.bin" --replace firmware="$fw" \
    --env console=d --env AutoLoad="$auto" "${envs[@]}" >/dev/null || return 2
  local w
  for w in stock ours; do
    TIMEOUT=${TIMEOUT:-300} "$here/dialog.sh" "$out/$w.bin" "$out/run-$w" -- "$@" >"$out/$w.driver" 2>&1
    cp "$out/run-$w/mace-a.log" "$out/$w-console.log" 2>/dev/null
  done
  if cmp -s "$out/ours-console.log" "$out/stock-console.log"; then
    echo "$p-$tag: console identical ($(wc -c <"$out/ours-console.log") bytes)"
    return 0
  fi
  echo "$p-$tag: console DIFFERS, see $out/{stock,ours}-console.log"
  diff <(cat -v "$out/stock-console.log" 2>/dev/null) <(cat -v "$out/ours-console.log" 2>/dev/null) | head -"${DIFFLINES:-40}"
  return 1
}

# A line at the monitor prompt, then the prompt again.
mon() { local l; for l in "$@"; do printf '%s\n' "sendcr:$l" "expect:> "; done; }

rc=0
# Play one scenario, or only those named on the command line.
run() {
  local name=$1; shift
  if [ ${#SELECT[@]} -eq 0 ] || [[ " ${SELECT[*]} " == *" $name "* ]]; then play "$@" || rc=1; fi
}

# boot's option scan: unknown options, -an (only the second character counts), a missing -f operand, no boot file.
mapfile -t s < <(mon 'boot' 'boot -x' 'boot -an' 'boot -f' 'boot --x' 'boot -' 'boot -f nosuch')
run boot-opts boot-opts No "" "${MON[@]}" "${s[@]}"

# boot -f with the four loader entries (-a, -n, both, neither), extra words, a repeated -f, a device that is not there.
mapfile -t s < <(mon 'boot -f nosuch -a' 'boot -f nosuch -n' 'boot -f nosuch -a -n' 'boot -f bogus(0)x' \
  'boot -f nosuch arg1 --opt' 'boot -f nosuch -f other' 'boot -n -f nosuch -a')
run boot-load boot-load No "" "${MON[@]}" "${s[@]}"

# single with no boot variables.
run single single No "" "${MON[@]}" "sendcr:single" "expect:press any key to continue: " "send:x" "expect:Option? "

# go: no entry, an entry that does not parse, one that does but has no memory descriptor behind it.
mapfile -t s < <(mon 'go' 'go zz' 'go 0 a b' 'go 80010000')
run go go No "" "${MON[@]}" "${s[@]}"

# Boot variables with two partitions and two files: menu item 1, boot, boot -n, boot -f -n, ls, single.
run cand cand No "$BOOT_VARS" "expect:Option? " "sendcr:1" "expect:press <enter> to return to the menu: " "sendcr:" "expect:Option? " \
  "sendcr:5" "expect:> " "sendcr:boot" "expect:> " "sendcr:boot -n" "expect:> " "sendcr:boot -f x -n arg" "expect:> " \
  "sendcr:ls" "expect:> " "sendcr:single" "expect:press any key to continue: " "send:x" "expect:Option? "

# The power-on autoboot: left alone (it ends at the key prompt), and stopped with Esc.
run auto auto Yes "$BOOT_VARS" "expect:press any key to continue: "
run auto-esc auto-esc Yes "$BOOT_VARS" "expect:press <Esc>" $'send:\x1b' "expect:Option? " "sendcr:5" "expect:> " \
  "sendcr:single" "expect:press any key to continue: " "send:x" "expect:Option? "
exit $rc
