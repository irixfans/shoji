#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU[_R5K].
# usage: dlg.sh SHOJI_DIR FWBIN TAG [--cpu NAME] -- STEP...
#   STEP: expect:TEXT | send:TEXT | sendcr:TEXT   (ordered; sendcr adds a carriage return)
# Packs FWBIN (the firmware segment) with the stock first stages into a console=d, AutoLoad=No image, boots it on
# QEMU's o2, plays the steps on the serial console, and compares the console bytes with the stock PROM's run of
# the same steps. Output goes to $S/dlg/TAG. Exit 0 when identical.
set -u
S=${M5_RUN:?directory holding unpack/ and the stock captures}
shoji=$1; fw=$2; tag=$3; shift 3
cpu=()
if [ "${1:-}" = "--cpu" ]; then cpu=(--cpu "$2"); shift 2; fi
[ "${1:-}" = "--" ] && shift
O=${M5_BUILD:?the tools/build -w directory}/out/fw
out=$S/dlg/$tag; rm -rf "$out"; mkdir -p "$out"
if [ "$fw" = stock ]; then
  img=$S/stock-d.bin
else
  python3 $shoji/tools/pack/pack.py $S/unpack/ip32prom.image.prom.json $out/ours.bin --replace sloader=$O/sloader/sloader.bin \
    --replace post1=$O/post1/post1.bin --replace firmware=$fw --env console=d --env AutoLoad=No >/dev/null || exit 2
  img=$out/ours.bin
fi
key=$(printf "%s|%s|%s|%s" "${cpu[*]:-}" "${QSRC:-}" "${OARGS:-}" "$*" | sha256sum | cut -c1-16)
sd=$S/dlg-stock/$key
if [ ! -f $sd/mace-a.log ]; then
  mkdir -p $sd
  "$(dirname "$0")"/dialog.sh $S/stock-d.bin $sd ${cpu[@]:+${cpu[@]}} -- "$@" >/dev/null 2>&1
fi
"$(dirname "$0")"/dialog.sh $img $out/run ${cpu[@]:+${cpu[@]}} -- "$@" >/dev/null 2>&1
cp $out/run/mace-a.log $out/ours-console.log
cp $sd/mace-a.log $out/stock-console.log
if cmp -s $out/ours-console.log $out/stock-console.log; then echo "console identical ($(wc -c < $out/ours-console.log) bytes)"; exit 0; fi
echo "console DIFFERS (stock $(wc -c < $out/stock-console.log) bytes, ours $(wc -c < $out/ours-console.log)): $out/{stock,ours}-console.log"
diff <(cat -v $out/stock-console.log) <(cat -v $out/ours-console.log) | head -${DIFFLINES:-30}
exit 1
