#!/bin/sh
# usage: build.sh [hal]   See tools/toolchain/build-hal.sh.
exec sh /src/tools/toolchain/build-hal.sh originit "$@"
