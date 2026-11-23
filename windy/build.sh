#!/bin/sh
# usage: build.sh [hal]   See tools/toolchain/build-hal.sh. The image is /w/out/hal/hal.dll;
# copy it to halwindy.dll on the install media.
exec sh /src/tools/toolchain/build-hal.sh windy "$@"
