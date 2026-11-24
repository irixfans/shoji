#!/bin/sh
# usage: trial.sh WORKDIR   Builds the crate, lays its functions over SGI's payload, runs that image on
# QEMU's origin200 to the end of the banner line and compares the run with the stock one.
#   PAYLOAD        promkit's unpacked payload (segments/ip27prom.bin)         required
#   STOCK_TRACE    the stock capture's trace.jsonl                            required
#   LAUNCHER, QEMU  an Launcher checkout with the dev plugin, a built QEMU tree  required
#   STOP_TEXT, LIMIT  where the run ends and its record cap (default: the banner line, 4 million); the stock
#                  trace must have been captured to the same point
# The trace (450 MB at full length) is deleted once compared. Run it from the shoji checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
w=$1
mkdir -p "$w"
w=$(cd "$w" && pwd)
: "${PAYLOAD:?}" "${STOCK_TRACE:?}" "${LAUNCHER:?}" "${QEMU:?}"
sh "$here/../build.sh" "$w/build" > "$w/build.log" 2>&1 || { tail -40 "$w/build.log"; exit 1; }
python3 -I "$root/tools/pack/overlay.py" "$PAYLOAD" "$w/build/ip27prom.elf" "$here/../functions.txt" "$w/hybrid.bin"
rm -rf "$w/cap"
python3 -I "$root/tools/compare/scenario.py" --origami "$LAUNCHER" --qemu "$QEMU" --machine origin200 \
  --firmware "$w/hybrid.bin" --out "$w/cap" --limit "${LIMIT:-4000000}" --tb --ram --stop-text "${STOP_TEXT:-Nov 18, 2003}" \
  --timeout 900 --idle-timeout 180 | tail -2
cat "$here"/../divergences.d/*.txt > "$w/allow.txt" 2>/dev/null || : > "$w/allow.txt"
status=0
python3 -I "$root/tools/compare/promtrace.py" --machine origin200 --functions "$here/../functions.txt" --ovf-map "$w/hybrid.bin.ovf" diff "$STOCK_TRACE" "$w/cap/trace.jsonl" \
  --ram --whole-run --allow "$w/allow.txt" || status=$?
rm -f "$w/cap/trace.jsonl"
exit $status
