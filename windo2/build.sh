#!/bin/sh
# usage: build.sh [hal|smoke]   See tools/toolchain/build-hal.sh.
exec sh /src/tools/toolchain/build-hal.sh windo2 "$@"
