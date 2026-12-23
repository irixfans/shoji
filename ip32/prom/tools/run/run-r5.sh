#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures, cap-r5k-stock-d), M5_BUILD (the tools/build -w directory), SHOJI_RUN_TOOL, M5_QEMU (a build with the O2's R5000 module).
# usage: run-r5.sh SHOJI_DIR FWBIN TAG   as run-d.sh but on the catalogue's R5000 module (r5000-200mhz-1mb; its EC and EP are module data)
# FWBIN is the proof build (SHOJI_VARIANT=proof, the default): the stock comparison has no boot art
# LE=1: as run-d.sh; the big-endian stock capture is compared with a little-endian run of the module
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
O=${M5_BUILD:?the tools/build -w directory}/out/fw
cd "$1"
python3 tools/pack/pack.py $S/unpack/ip32prom.image.prom.json $S/ours-r5-$3.bin --replace sloader=$O/sloader/sloader.bin --replace post1=$O/post1/post1.bin --replace firmware=$2 --env console=d --env AutoLoad=No >/dev/null
rm -rf $S/cap-ours-r5-$3
python3 tools/compare/scenario.py --run-tool ${SHOJI_RUN_TOOL:?the run tool} --qemu ${M5_QEMU:?a QEMU build tree} --firmware $S/ours-r5-$3.bin --out $S/cap-ours-r5-$3 --ram --tb --stop-text 'Option? ' --limit 40000000 --cpu r5000-200mhz-1mb ${LE:+--le} 2>&1 | tail -2
python3 tools/compare/promtrace.py diff $S/cap-r5k-stock-d/trace.jsonl $S/cap-ours-r5-$3/trace.jsonl --ram --whole-run --allow ${ALLOW:-ip32/prom/divergences-r5.txt} ${LE:+--allow ip32/prom/divergences-le.txt --ours-le --resync} 2>&1 | tail -14
