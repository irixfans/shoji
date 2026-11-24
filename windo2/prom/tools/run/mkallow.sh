#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU[_R5K].
# usage: mkallow.sh SHOJI_DIR OUTDIR MODULE_ID...
# Writes OUTDIR/allow-d.txt and allow-g.txt: the repo's divergence lists with the skip windows regenerated as if
# the named modules were rebuilt (slice set to 3 in a private copy of the module map). Use with
#   ALLOW=OUTDIR/allow-d.txt run-d.sh ...      ALLOW=OUTDIR/allow-g.txt run-g.sh ...
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
shoji=$1; out=$2; shift 2
mkdir -p "$out"
python3 - "$shoji/windo2/prom/firmware-modules.json" "$out/modules.json" "$@" <<'PY'
import json,sys
d=json.load(open(sys.argv[1]))
ids=set(sys.argv[3:])
hit=set()
for m in d['modules']:
    if m['id'] in ids: m['slice']='3'; hit.add(m['id'])
assert hit==ids, ids-hit
json.dump(d,open(sys.argv[2],'w'))
PY
for t in d g; do
  suffix=; if [ $t = g ]; then suffix=-g; fi
  base=$shoji/windo2/prom/divergences$suffix.txt
  python3 $shoji/windo2/prom/tools/skipwin.py "$out/modules.json" $S/cap-stock-$t/trace.jsonl > "$out/skip-$t.txt"
  grep -v '^skipn' $base > "$out/allow-$t.txt"
  cat "$out/skip-$t.txt" >> "$out/allow-$t.txt"
  echo "$t: $(grep -c '^skipn' "$out/skip-$t.txt") windows"
done
