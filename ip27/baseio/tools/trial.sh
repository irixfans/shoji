#!/bin/sh
# usage: trial.sh WORKDIR   Builds the crate, lays its functions over SGI's monitor image, puts that into the CPU PROM
# payload, runs it on QEMU's origin200 from the monitor's first instruction to the slice's last console line and compares
# the run with the stock one.
#   PAYLOAD        promkit's unpacked CPU PROM (segments/ip27prom.bin)          required
#   STOCK_TRACE    the stock capture's trace.jsonl, cut at the slice's end      required
#   SHOJI_RUN_TOOL, QEMU  the run tool (with the dev plugin's `from` lines) and a built QEMU tree  required
#   SLICE          the slice's env file under slices.d/ (default b1.env)
#   CODEC          the gzip stream's codec for the hybrid (baseio.py embed --codec); slice 5 needs gzip7, see its env file
#   KEEP_TRACE=1   keep cap/trace.jsonl after the comparison
#   STOCK_ONLY=1   capture SGI's own PAYLOAD instead (no build, no comparison); the trace stays in WORKDIR/cap
#   PATCH_ELF=OFFSET:HEXBYTES  change bytes of the hybrid image before it is packed: the negative test, which must diverge
#   MENU           what to type at the menu before CMDS, in the plugin's escapes (default option 5, `5\r`)
#   CMDS           console commands to type at the menu after option 5, one a line, and TYPE_DEV the plugin's `dev type` lines
#                  that say where the guest waits for input (slice 5; slices.d/b5.env)
# The trace (about 150 bytes a record) is deleted once compared. Run it from the shoji checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
w=$1
mkdir -p "$w"
w=$(cd "$w" && pwd)
: "${PAYLOAD:?}" "${STOCK_TRACE:-}" "${SHOJI_RUN_TOOL:?}" "${QEMU:?}"
. "$here/../slices.d/${SLICE:-b1.env}"
# CMDS become the plugin's scripted console input (`dev type`): the text is typed at the guest's waits by counts the
# guest makes, so a capture does not depend on when a host typed.
set --
if [ -n "${CMDS:-}" ]; then
  text=${MENU:-'5\r'}
  while IFS= read -r c; do text="$text$(printf '%s' "$c" | sed 's/ /\\040/g')\\r"; done <<EOF
$CMDS
EOF
  set -- --dev "dev type text $text"
  while IFS= read -r l; do set -- "$@" --dev "$l"; done <<EOF
$TYPE_DEV
EOF
fi
if [ -n "${STOCK_ONLY:-}" ]; then
  cp "$PAYLOAD" "$w/hybrid.bin"
else
sh "$here/../build.sh" "$w/build" > "$w/build.log" 2>&1 || { tail -40 "$w/build.log"; exit 1; }
python3 -I "$root/tools/pack/baseio.py" extract "$PAYLOAD" "$w/stock.elf"
python3 -I "$root/tools/pack/overlay.py" --profile io6 "$w/stock.elf" "$w/build/io6prom.elf" "$here/../functions.txt" "$w/hybrid.elf"
if [ -n "${PATCH_ELF:-}" ]; then
  python3 -I -c 'import sys; p = open(sys.argv[1], "r+b"); o, _, b = sys.argv[2].partition(":"); p.seek(int(o, 0)); p.write(bytes.fromhex(b))' "$w/hybrid.elf" "$PATCH_ELF"
fi
python3 -I "$root/tools/pack/baseio.py" embed ${CODEC:+--codec "$CODEC"} "$PAYLOAD" "$w/hybrid.elf" "$w/hybrid.bin"
fi
# A container start now and then fails in crun before the run begins (nothing recorded): try again, up to three times.
for try in 1 2 3; do
  rm -rf "$w/cap"
  python3 -I "$root/tools/compare/scenario.py" --run-tool "$SHOJI_RUN_TOOL" --qemu "$QEMU" --machine origin200 \
    --firmware "$w/hybrid.bin" --out "$w/cap" --limit "$LIMIT" --tb --ram --dev "$FROM" --stop-text "$STOP_TEXT" \
    "$@" --timeout "${TIMEOUT:-1800}" --idle-timeout "${IDLE:-900}" | tail -2
  [ -e "$w/cap/trace.jsonl" ] && break
done
[ -z "${STOCK_ONLY:-}" ] || exit 0
cat "$here"/../divergences.d/*.txt > "$w/allow.txt" 2>/dev/null || : > "$w/allow.txt"
status=0
python3 -I "$root/tools/compare/promtrace.py" --machine origin200 --code-window 0xc000000011c00000,0xa800000001c00000:0x80000 \
  --functions "$here/../functions.txt" diff "$STOCK_TRACE" "$w/cap/trace.jsonl" --ram --whole-run --allow "$w/allow.txt" \
  --stock-image "$w/stock.elf" --ours-image "$w/hybrid.elf" || status=$?
[ "${KEEP_TRACE:-}" = 1 ] || rm -f "$w/cap/trace.jsonl"
exit $status
