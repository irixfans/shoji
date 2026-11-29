#!/bin/sh
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU[_R5K].
# usage: run-r5.sh SHOJI_DIR FWBIN TAG   as run-d.sh but on QEMU's R5000 O2 offering (ec=3 ep=5 test inputs)
# M5_ORIGAMI must accept --cpu on the o2: Launcher main refuses it since 2026-11-08 (see ip32/prom/README.md)
# FWBIN is the proof build (SHOJI_VARIANT=proof, the default): the stock comparison has no boot art
set -eu
S=${M5_RUN:?directory holding unpack/ and the stock captures}
O=${M5_BUILD:?the tools/build -w directory}/out/fw
cd "$1"
python3 tools/pack/pack.py $S/unpack/ip32prom.image.prom.json $S/ours-r5-$3.bin --replace sloader=$O/sloader/sloader.bin --replace post1=$O/post1/post1.bin --replace firmware=$2 --env console=d --env AutoLoad=No >/dev/null
rm -rf $S/cap-ours-r5-$3
python3 tools/compare/scenario.py --origami ${M5_ORIGAMI:?an Launcher checkout} --qemu ${M5_QEMU_R5K:?a QEMU build tree for the R5000 offering} --firmware $S/ours-r5-$3.bin --out $S/cap-ours-r5-$3 --ram --tb --stop-text 'Option? ' --limit 40000000 --cpu r5000-200mhz-1mb --set ec=3 --set ep=5 2>&1 | tail -2
python3 tools/compare/promtrace.py diff $S/cap-r5k-stock-d/trace.jsonl $S/cap-ours-r5-$3/trace.jsonl --ram --whole-run --allow ${ALLOW:-ip32/prom/divergences-r5.txt} 2>&1 | tail -14
