#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), SHOJI_RUN_TOOL, M5_QEMU[_R5K].
# usage: run-d.sh SHOJI_DIR FWBIN TAG   pack ours (console=d), capture to Option?, diff vs stock
# FWBIN is the proof build (SHOJI_VARIANT=proof, the default): the stock comparison has no boot art
# LE=1: FWBIN, $O's sloader and post1 are little-endian builds; the CPU runs little-endian and the diff lists each divergence window
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
O=${M5_BUILD:?the tools/build -w directory}/out/fw
cd "$1"
python3 tools/pack/pack.py $S/unpack/ip32prom.image.prom.json $S/ours-$3.bin --replace sloader=$O/sloader/sloader.bin --replace post1=$O/post1/post1.bin --replace firmware=$2 --env console=d --env AutoLoad=No >/dev/null
rm -rf $S/cap-ours-$3
python3 tools/compare/scenario.py --run-tool ${SHOJI_RUN_TOOL:?the run tool} --qemu ${M5_QEMU:?a QEMU build tree} --firmware $S/ours-$3.bin --out $S/cap-ours-$3 --ram --tb --stop-text 'Option? ' --limit 40000000 ${LE:+--le} 2>&1 | tail -2
python3 tools/compare/promtrace.py diff $S/cap-stock-d/trace.jsonl $S/cap-ours-$3/trace.jsonl --ram --whole-run --allow ${ALLOW:-ip32/prom/divergences.txt} ${LE:+--allow ip32/prom/divergences-le.txt --ours-le --resync} 2>&1 | tail -12
