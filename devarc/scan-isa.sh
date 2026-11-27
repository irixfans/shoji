#!/bin/sh
# usage: scan-isa.sh OBJDUMP ELF [mips3]   Fails on a MIPS32-only instruction an
# R5000 lacks, and with mips3 on the MIPS IV ones an R4400 lacks too. QEMU's
# R5000 accepts them, so the emulator cannot catch these.
set -eu
objdump=$1
elf=$2
# LLVM pads the end of an n64 function with the word 0x04170001 (a MIPS64r6 SIGRIE, never reached: it follows a
# jump); with SCAN_PAD=1 that word is not counted as an instruction.
all=$("$objdump" -d --mcpu=mips4 --mattr=+mips4,+gp64 "$elf" |
  awk -F'\t' -v pad="${SCAN_PAD:-0}" 'NF>1 { if (pad == 1 && $1 ~ / 04 17 00 01 *$/) next; split($2,a," "); print a[1] }' | sort -u)
bad=$(echo "$all" | grep -x -E 'mul|madd|maddu|msub|msubu|clz|clo|seb|seh|rotr|rotrv|ins|ext|wsbh|di|ei|jalr\.hb|jr\.hb|mfhc[0-9]|mthc[0-9]|<unknown>' || true)
if [ "${3:-}" = mips3 ]; then
  bad="$bad $(echo "$all" | grep -x -E 'movz|movn|movf|movt|pref|prefx|ldxc1|lwxc1|sdxc1|swxc1|madd\.[sd]|msub\.[sd]|nmadd\.[sd]|nmsub\.[sd]|recip\.[sd]|rsqrt\.[sd]' || true)"
fi
bad=$(echo $bad)
if [ -n "$bad" ]; then
  echo "scan-isa: instructions the target CPU lacks:" >&2
  echo "$bad" >&2
  exit 1
fi
echo "scan-isa: ok, $(echo "$all" | wc -l) distinct mnemonics"
