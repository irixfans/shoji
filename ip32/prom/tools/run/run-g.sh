#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), SHOJI_RUN_TOOL, M5_QEMU[_R5K].
# usage: run-g.sh SHOJI_DIR FWBIN TAG   pack ours (console=g), capture 1.7M records, diff vs stock, compare screendump
# FWBIN is the proof build (SHOJI_VARIANT=proof, the default): the stock comparison has no boot art
# STOP_IC: instruction count to stop at (default 2000000000, the stock capture's, which draws the menu)
# LE=1: as run-d.sh (LIMIT=1900000 when the little-endian trace would reach the 1.7 million cap)
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
O=${M5_BUILD:?the tools/build -w directory}/out/fw
cd "$1"
python3 tools/pack/pack.py $S/unpack/ip32prom.image.prom.json $S/ours-g-$3.bin --replace sloader=$O/sloader/sloader.bin --replace post1=$O/post1/post1.bin --replace firmware=$2 --env console=g --env AutoLoad=No >/dev/null
rm -rf $S/cap-ours-g-$3
python3 tools/compare/scenario.py --run-tool ${SHOJI_RUN_TOOL:?the run tool} --qemu ${M5_QEMU:?a QEMU build tree} --firmware $S/ours-g-$3.bin --out $S/cap-ours-g-$3 --stop-ic ${STOP_IC:-2000000000} --tb --limit ${LIMIT:-1700000} --screendump shot.ppm ${LE:+--le} 2>&1 | tail -2
python3 tools/compare/promtrace.py diff $S/cap-stock-g/trace.jsonl $S/cap-ours-g-$3/trace.jsonl --until-idle --allow ${ALLOW:-ip32/prom/divergences-g.txt} ${LE:+--allow ip32/prom/divergences-le.txt --ours-le --resync} 2>&1 | tail -12
cmp $S/cap-stock-g/shot.ppm $S/cap-ours-g-$3/shot.ppm && echo "screendump identical"
