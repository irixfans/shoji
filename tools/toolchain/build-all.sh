#!/bin/bash
# usage: build-all.sh WORK_DIR   Builds the image if missing, unpacks the kits,
# then builds and checks the test driver and HAL into WORK_DIR.
set -eu
W=$1
here=$(cd "$(dirname "$0")" && pwd)
engine=${CONTAINER_ENGINE:-podman}
mkdir -p "$W/spike" "$W/home"
cp -r "$here"/{build.sh,mkinc.sh,elf2coff.py,peinfo.py,verify.sh,extract.sh,src} "$W/spike/"
"$engine" image exists localhost/shoji-toolchain ||
  "$engine" build --memory 8g -t localhost/shoji-toolchain -f "$here/Containerfile" "$here"
"$here/ctr" "$W" sh /w/spike/extract.sh
"$here/ctr" "$W" sh /w/spike/build.sh
"$here/ctr" "$W" sh /w/spike/verify.sh
