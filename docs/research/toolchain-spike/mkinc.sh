#!/bin/sh
# Build lower-case symlink farms of the DDK and VC++ include dirs (the
# kit trees are upper-case; clang on Linux is case-sensitive). Run in /w.
set -eu
farm() { mkdir -p "$2"; for f in "$1"/*; do [ -f "$f" ] && ln -sf "$(readlink -f "$f")" "$2/$(basename "$f" | tr A-Z a-z)"; done; }
farm kits/ddk40b2/DDK/INC inc-ddk
farm kits/vc40x/MSDEV/INCLUDE inc-crt
