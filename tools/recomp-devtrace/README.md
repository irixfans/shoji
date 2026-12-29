# recomp-devtrace: which code of a translated PROM touches devices

A translated little-endian O2 PROM reaches devices only through reversing accessors. `recomp-crate` decides that by
static analysis ([recomp/README.md](../../recomp/README.md)); this checks the decision against a boot. It serves the
O2 (IP32, R5000) on QEMU's `o2` machine. It needs no change to QEMU: `devtrace.c` is a TCG plugin (plugin API 7).

```sh
cc -shared -fPIC -I"$QEMU_PLUGIN_INCLUDE" $(pkg-config --cflags glib-2.0) -o devtrace.so devtrace.c
recomp-link CRATE TARGET.json OUT PROM.json ... --trace-devices
qemu-system-mips64 ... -plugin ./devtrace.so,out=trace.tsv
python3 check.py trace.tsv OUT/firmware.elf CRATE
```

`QEMU_PLUGIN_INCLUDE` is the directory with the `qemu-plugin.h` of the QEMU that runs. `--trace-devices` keeps the
runtime's accessors out of line, so that an access whose address lies in a translated routine was made by the routine
itself. Byte accesses are left out, since a byte has no order. A boot proves nothing about code it never ran.

`trace.tsv` holds addresses of the image linked from SGI's data, so it is not committed. `python3 -m unittest
test_check` tests the check.
