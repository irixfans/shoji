#!/bin/sh
# usage: mkpatch.sh HOOK.BIN [indigo2]   Prints the load-time patch for the IP24 5.3 PROM (the
# IP22 5.3 Rev E PROM with `indigo2`) as "image offset, word" lines: the reset path's call to the
# flip routine becomes a jump to the hook, which lives in the image's free area. Only words built
# here are listed, no PROM bytes. Hook words are big-endian, as in the image.
set -eu
hook=0xbfc7fa00
case "${2:-}" in
  indigo2) pin=cb37a7122629b367e418eda87660a627a2e7d79a7cf28401bd1162b90328d57a ;;
  "") pin=08712626f4b43cc3b42c439f73f48c2ecc45888643f0f1879b2f0809989bb7c5 ;;
  *) echo "mkpatch: unknown board $2" >&2; exit 2 ;;
esac
echo "# devarc indy PROM patch for iris prom_patch: image offset, word"
echo "prom-blake3 $pin"
printf '%x %08x\n' $((0x3f4)) $((0x08000000 | ((hook >> 2) & 0x3ffffff)))
od -An -v -tx4 --endian=big -w4 "$1" | awk -v base=$((hook - 0xbfc00000)) '{ printf "%x %s\n", base + 4 * (NR - 1), $1 }'
