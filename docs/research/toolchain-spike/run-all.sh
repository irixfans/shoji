#!/bin/bash
# usage: run-all.sh SCRATCH_DIR   (from tools/launcher scratch new; never /tmp)
# Builds the image if missing, then extract -> inventory -> build -> verify -> modern-tool probes.
set -eu
S=$1
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
mkdir -p "$S/spike" "$S/home"
cp -r "$here"/{build.sh,mkinc.sh,elf2coff.py,peinfo.py,inventory.py,verify.sh,extract.sh,modern-tools.sh,src} "$S/spike/"
"$root/tools/container-engine" image exists localhost/nt-mips-spike || \
  "$root/tools/container-engine" build --memory 8g -t localhost/nt-mips-spike -f "$here/Containerfile" "$here"
"$here/ctr" "$S" sh /w/spike/extract.sh
for k in ddk31 ddk351 ddk40b2 ddk40x vc20x vc40x win32sdk35 win32sdk40b msdk msvcnt; do
  "$here/ctr" "$S" sh -c "cd /w/kits && python3 -I /w/spike/inventory.py $k > /w/inv-$k.txt"
done
"$here/ctr" "$S" sh /w/spike/build.sh
"$here/ctr" "$S" sh /w/spike/verify.sh
"$here/ctr" "$S" sh /w/spike/modern-tools.sh
