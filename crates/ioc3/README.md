# ioc3

The IOC3 SuperIO on the Bridge, relative to the card's memory BAR0: its interrupt registers, the two 16550-style serial ports (the HAL's polled console on port A, `ioc3ser.sys` on port B), and the PS/2 keyboard and mouse controller that `ioc3kbd.sys` drives. The Ethernet MAC is in `ioc3-eth`.

**Hardware.** The IOC3 on the Origin 200 (Bridge device 2). The design also names it for the Octane and IP35 machines, which have not been run. Revision not recorded in the code.

**Unsure.**
- Byte registers sit at address XOR 3 once the Bridge is little-endian. That was measured on QEMU's Bridge little-endian branch. Whether hardware does the same is unknown. The `spike-model` feature turns it off for the older spike branch.
- The UART divisor is not programmed; the firmware's rate stands. The UART clock is not known.

**Sources.**
- The [OrigiNT design](../../docs/designs/origint-nt-platform.md) for the chip's facts.
- The PS/2 register offsets and receive slots follow Linux's driver (software expectation).
- The 460.8 kbaud base is the SGI manual's rating, as the code comment says. I did not check that rating.

**Build and test.** `tools/build -w DIR check` runs the host tests, including the spike variant with `--features ioc3/spike-model`.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 4.10, 5.2 and 5.3. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-24.
