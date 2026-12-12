#!/bin/sh
# usage: mkdisk.sh OUTDIR ISO [INSTALLED_RAW]
# Builds OUTDIR/ramdisk.img: an MBR disk with two FAT partitions for the
# loader's RAM disk. Partition 1 (system) holds osloader and hal.dll from the
# NT 4.0 MIPS CD; partition 2 holds \WINNT\system32 with the CD's kernel. The
# installed SYSTEM hive, boot drivers, NLS tables and OEM font come from a raw
# image of an installed NT 4.0 MIPS disk (INSTALLED_RAW), whose first partition
# starts at LBA 32 and whose extended partition's logical drive is at LBA
# 12288+32; without it the image has the CD's kernel only and osloader stops
# at the missing hive. Nothing from Microsoft is committed; run in the toolchain
# container so mtools, cabextract and python3 come from the image.
set -eu
out=$1
iso=$2
inst=${3:-}
engine=${CONTAINER_ENGINE:-$(dirname "$0")/../tools/toolchain/engine}
mkdir -p "$out"
$engine run --rm --memory 4g -v "$out":/out -v "$iso":/iso.iso:ro \
  ${inst:+-v "$inst":/inst.raw:ro} -e INST="${inst:+yes}" \
  -v "$(cd "$(dirname "$0")" && pwd)/mkdisk-inner.sh":/mkdisk-inner.sh:ro \
  localhost/shoji-toolchain sh -eu /mkdisk-inner.sh
ls -l "$out/ramdisk.img"
