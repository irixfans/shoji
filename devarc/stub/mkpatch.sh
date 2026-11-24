#!/bin/sh
# usage: mkpatch.sh HOOK.BIN   Prints the load-time patch for the IP24 5.3 PROM
# as "image offset, word" lines: the reset path's call to the flip routine becomes
# a jump to the hook, which lives in the image's free area. Only words built
# here are listed, no PROM bytes. Hook words are big-endian, as in the image.
set -eu
hook=0xbfc7fa00
echo "# devarc indy PROM patch for iris prom_patch: image offset, word"
echo "prom-blake3 08712626f4b43cc3b42c439f73f48c2ecc45888643f0f1879b2f0809989bb7c5"
printf '%x %08x\n' $((0x3f4)) $((0x08000000 | ((hook >> 2) & 0x3ffffff)))
od -An -v -tx4 --endian=big -w4 "$1" | awk -v base=$((hook - 0xbfc00000)) '{ printf "%x %s\n", base + 4 * (NR - 1), $1 }'
