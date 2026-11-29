# ioc2

The IOC2 I/O controller of the Indy (IP24) and the Indigo2 (IP22). The IOC block is at physical `0x1fbd9800` on
both machines. `ioc` covers the system ID, the front-panel power-on bit, serial channel B (polled transmit and
receive), and `power_off`, which does not return on hardware. Every register is 8 bits wide and takes a byte
access at word offset +0.

On the Indy, `int3` is the INT3 interrupt controller inside the IOC. It maps sources to vectors and IRQLs, and
keeps a mirror of what the HAL has enabled, so the demultiplexer never serves a masked bit. It also reads and
clears the 8254 timer interrupt latches. The Indigo2 has a separate INT2 block at `0x1fbd9000` (HPC3 PBUS channel 4; Linux `ip22-hpc.c` and `hpc3.h`). Linux uses the INT3 register
structure for it, so the HAL does too (software expectation).

**Hardware.** IOC2 on the Indy. Unsure: the Indigo2's IOC and INT2 beyond that, on hardware.

**Sources.** The IOC specification, section 4, cited in the code.

Unsure: the module comment in `ioc.rs` lists the 8254 among this crate's contents. The counter code is in `ip22hw`
(`timer.rs`). This crate has only the 8254's interrupt latch bits.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** The crate has no tests of its own. Its code runs under the host tests of `ip22hw`
(`tests_ioc2.rs`):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (section 4.2).
[windy.md](../../docs/notebooks/windy.md) (2026-11-24) records the move into this crate.
