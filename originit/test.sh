#!/bin/sh
# usage: test.sh [cargo test args]   See tools/toolchain/test-host.sh.
exec sh /src/tools/toolchain/test-host.sh originit "$@"
