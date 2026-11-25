# crime

The O2's CRIME system controller (IP32). The crate has the register addresses (ID, CONTROL, INT_STATUS, INT_MASK and
TIMER) and the byte-order rule that the CRIME and MACE bus gives a little-endian CPU. Those registers are 64 bits
wide. `rule` converts the wide values. A wide register reads back byte-swapped and a byte register does not. The
`be32` and `be64` helpers convert descriptor fields that a device reads from RAM as big-endian.

`WIDE_SWAPPED` is on by default. The `wide-native` feature keeps the register's own byte order instead, which is
what the spike QEMU model does. CONTROL bit 11 is the cold reset.

**Hardware.** CRIME on the O2 (IP32). The windo2 design cites the CRIME 1.5 specification. The HAL reads the
CRIME revision at boot, and that revision selects the error-register offsets. The crate itself does not.

Unsure: the byte-order rule is an approximation, not a measured fact. The O2 design says no document describes
what CRIME does for a little-endian CPU, and no hardware run has settled it.

**Sources.** The CRIME 1.5 specification, as cited in the windo2 design. The byte rule itself is the design's
approximation.

Chips reading repository: the commit the windo2 design pins (`815f5956`). The pages were not re-read for this README.

**Build and test.** The crate has two tests of its own in `lib.rs`:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p crime
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (sections 2 and 3) and
[o2-little-endian.md](../../docs/designs/o2-little-endian.md). The move out of the port crates is in
[shared.md](../../docs/notebooks/shared.md) (2026-11-24).
