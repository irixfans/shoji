#!/bin/sh
# usage: farm.sh DDK_ROOT FARM_DIR [CRT_INCLUDE_DIR]
# Lower-case symlink farms of the NT 4.0 DDK header directories (the kit tree is
# upper case, clang on Linux is case-sensitive). One directory per source tree so
# a subset can name the trees it includes. Nothing is copied.
set -eu
ddk=$1
farm=$2
one() { # NAME SRC_DIR
  mkdir -p "$farm/$1"
  for f in "$ddk/$2"/*; do
    [ -f "$f" ] && ln -sf "$(readlink -f "$f")" "$farm/$1/$(basename "$f" | tr A-Z a-z)"
  done
  return 0
}
one inc inc
one storage src/storage/inc
one network src/network/inc
one video src/video/inc
# ntddk.h wants excpt.h, string.h and friends from the C runtime include dir
if [ $# -ge 3 ]; then
  mkdir -p "$farm/crt"
  for f in "$3"/*; do
    [ -f "$f" ] && ln -sf "$(readlink -f "$f")" "$farm/crt/$(basename "$f" | tr A-Z a-z)"
  done
fi
