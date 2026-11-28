#!/bin/sh
# usage: trial.sh WORKDIR   Builds the crate, lays its functions over SGI's monitor image, puts that into the CPU PROM
# payload, runs it on QEMU's origin200 from the monitor's first instruction to the slice's last console line and compares
# the run with the stock one.
#   PAYLOAD        promkit's unpacked CPU PROM (segments/ip27prom.bin)          required
#   STOCK_TRACE    the stock capture's trace.jsonl, cut at the slice's end      required
#   LAUNCHER, QEMU  an Launcher checkout with the dev plugin's `from` lines, a built QEMU tree  required
#   SLICE          the slice's env file under slices.d/ (default b1.env)
#   KEEP_TRACE=1   keep cap/trace.jsonl after the comparison
#   PATCH_ELF=OFFSET:HEXBYTES  change bytes of the hybrid image before it is packed: the negative test, which must diverge
# The trace (about 150 bytes a record) is deleted once compared. Run it from the shoji checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
w=$1
mkdir -p "$w"
w=$(cd "$w" && pwd)
: "${PAYLOAD:?}" "${STOCK_TRACE:?}" "${LAUNCHER:?}" "${QEMU:?}"
. "$here/../slices.d/${SLICE:-b1.env}"
sh "$here/../build.sh" "$w/build" > "$w/build.log" 2>&1 || { tail -40 "$w/build.log"; exit 1; }
python3 -I "$root/tools/pack/baseio.py" extract "$PAYLOAD" "$w/stock.elf"
python3 -I "$root/tools/pack/overlay.py" --profile io6 "$w/stock.elf" "$w/build/io6prom.elf" "$here/../functions.txt" "$w/hybrid.elf"
if [ -n "${PATCH_ELF:-}" ]; then
  python3 -I -c 'import sys; p = open(sys.argv[1], "r+b"); o, _, b = sys.argv[2].partition(":"); p.seek(int(o, 0)); p.write(bytes.fromhex(b))' "$w/hybrid.elf" "$PATCH_ELF"
fi
python3 -I "$root/tools/pack/baseio.py" embed "$PAYLOAD" "$w/hybrid.elf" "$w/hybrid.bin"
# A container start now and then fails in crun before the run begins (nothing recorded): try again, up to three times.
for try in 1 2 3; do
  rm -rf "$w/cap"
  python3 -I "$root/tools/compare/scenario.py" --origami "$LAUNCHER" --qemu "$QEMU" --machine origin200 \
    --firmware "$w/hybrid.bin" --out "$w/cap" --limit "$LIMIT" --tb --ram --dev "$FROM" --stop-text "$STOP_TEXT" \
    --timeout "${TIMEOUT:-1800}" --idle-timeout "${IDLE:-900}" | tail -2
  [ -e "$w/cap/trace.jsonl" ] && break
done
cat "$here"/../divergences.d/*.txt > "$w/allow.txt" 2>/dev/null || : > "$w/allow.txt"
status=0
python3 -I "$root/tools/compare/promtrace.py" --machine origin200 --code-window 0xc000000011c00000,0xa800000001c00000:0x80000 \
  --functions "$here/../functions.txt" diff "$STOCK_TRACE" "$w/cap/trace.jsonl" --ram --whole-run --allow "$w/allow.txt" \
  --stock-image "$w/stock.elf" --ours-image "$w/hybrid.elf" || status=$?
[ "${KEEP_TRACE:-}" = 1 ] || rm -f "$w/cap/trace.jsonl"
exit $status
