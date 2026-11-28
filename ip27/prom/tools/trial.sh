#!/bin/sh
# usage: trial.sh WORKDIR   Builds the crate, lays its functions over SGI's payload, runs that image on
# QEMU's origin200 to the end of the banner line and compares the run with the stock one.
#   PAYLOAD        promkit's unpacked payload (segments/ip27prom.bin)         required
#   STOCK_TRACE    the stock capture's trace.jsonl                            required
#   LAUNCHER, QEMU  an Launcher checkout with the dev plugin, a built QEMU tree  required
#   STOP_TEXT, LIMIT  where the run ends and its record cap (default: the banner line, 4 million); the stock
#                  trace must have been captured to the same point
#   TIMEOUT, IDLE  the run's wall-clock limit and the seconds its trace may stop growing (default 900, 180)
#   KEEP_TRACE=1   keep cap/trace.jsonl after the comparison
#   RAM=0          leave out the RAM stores (a run to a far stop text, past the copy, is too big with them)
#   COPY_CHECK=1   also check that the PROM's copy of itself in RAM equals the image, for ours and for stock
#                  (the run must end after the copy; the stock capture's directory holds node0-flash.raw)
# The trace (about 150 bytes a record) is deleted once compared. Refuses to run with less than twice
# LIMIT*160 bytes free under the work dir. Run it from the shoji checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
w=$1
mkdir -p "$w"
w=$(cd "$w" && pwd)
ram=1
[ "${RAM:-1}" = 0 ] && ram=
: "${PAYLOAD:?}" "${STOCK_TRACE:?}" "${LAUNCHER:?}" "${QEMU:?}"
need=$(( ${LIMIT:-4000000} * 320 ))
avail=$(df -P -B1 "$w" | awk 'NR == 2 { print $4 }')
[ "$avail" -ge "$need" ] || { echo "trial: $avail bytes free under $w, need $need (twice LIMIT*160)" >&2; exit 1; }
sh "$here/../build.sh" "$w/build" > "$w/build.log" 2>&1 || { tail -40 "$w/build.log"; exit 1; }
python3 -I "$root/tools/pack/overlay.py" "$PAYLOAD" "$w/build/ip27prom.elf" "$here/../functions.txt" "$w/hybrid.bin"
rm -rf "$w/cap"
python3 -I "$root/tools/compare/scenario.py" --origami "$LAUNCHER" --qemu "$QEMU" --machine origin200 \
  --firmware "$w/hybrid.bin" --out "$w/cap" --limit "${LIMIT:-4000000}" --tb ${ram:+--ram} --stop-text "${STOP_TEXT:-Nov 18, 2003}" \
  --timeout "${TIMEOUT:-900}" --idle-timeout "${IDLE:-180}" | tail -2
cat "$here"/../divergences.d/*.txt > "$w/allow.txt" 2>/dev/null || : > "$w/allow.txt"
status=0
python3 -I "$root/tools/compare/promtrace.py" --machine origin200 --functions "$here/../functions.txt" --ovf-map "$w/hybrid.bin.ovf" diff "$STOCK_TRACE" "$w/cap/trace.jsonl" \
  ${ram:+--ram --whole-run} --allow "$w/allow.txt" --stock-image "$PAYLOAD" --ours-image "$w/hybrid.bin" || status=$?
if [ -n "${COPY_CHECK:-}" ]; then
  printf 'ours  '
  python3 -I "$here/copycheck.py" "$w/cap/trace.jsonl" "$w/hybrid.bin" "$w/cap/node0-flash.raw" || status=$?
  printf 'stock '
  python3 -I "$here/copycheck.py" "$STOCK_TRACE" "$PAYLOAD" "$(dirname "$STOCK_TRACE")/node0-flash.raw" || status=$?
fi
[ "${KEEP_TRACE:-}" = 1 ] || rm -f "$w/cap/trace.jsonl"
exit $status
