#!/bin/sh
# Sourced by build-hal.sh: the lower-case DDK header farm nt-bindings generates from.
rm -rf /w/farm
sh /w/crates/nt-bindings/farm.sh /w/kits/ddk40x/ddk /w/farm /w/kits/vc40x/MSDEV/INCLUDE
export NT_DDK_FARM=/w/farm NT_DDK_DEF_DIR=/w/out/nt-def
