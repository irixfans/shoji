#!/bin/sh
# usage: test.sh [cargo test args]   See tools/toolchain/test-host.sh. The drivers build only for the NT target, so
# the host tests are named by package; a driver with none stays out.
exec sh /src/tools/toolchain/test-host.sh drivers -p serialport -p sccser -p gdiscene-app -p mptest-app -p ps2port -p ioc3kbd -p ioc4kbd -p macekbd -p usbohci -p usbehci -p ioc3ser -p ntglue -p mgras-gl -p kona-gl-dll "$@"
