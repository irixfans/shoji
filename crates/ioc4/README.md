# ioc4

The IOC4 on the IO9 of the Origin 350, Onyx 350 and Tezro (configuration device 1 on the PIC's head 0, PCI `10a9:100a`): where its four 16550 UARTs sit relative to the memory BAR0, the byte lane rule that reaches them from a little-endian CPU, and the polled UART 0 the HAL uses as console and debugger port. The PS/2 block (`ioc4::ps2`, five 32-bit registers at `0x200`) is here for `ioc4kbd.sys`. The serial ring, ATA channel and GPIO are not; the byte-bus clock is read by the HAL's M48T35 code.

**Hardware.** Revision `0x53` in the published Origin 350 captures. Nothing here has run on a machine. On QEMU's `origin350` with the little-endian PIC mode (an earlier change) UART 0 carries the NT ARC stage's console through `set_baud` and the byte lane, by the stage's `pic` build. The model implements the same lane rule, so that agreement is not independent evidence.

**Unsure.**
- The byte lane is rule R's inference: a byte register is at its address xor 3 (`BYTE_LANE`). SGI's Linux on a little-endian Itanium lays the UART out as IRIX's with each group of four bytes reversed, which fits; no source measures it on a little-endian MIPS host. QEMU's IOC4 keeps the plain offset without an earlier change (the model's gap P3); with it the model uses the same rule.
- The console keeps the divisor the firmware set. The UART's input clock (33.33 or 66.67 MHz from the PIC's Control bits 5:4) is only needed by the serial driver, which is not written.

**Sources.** The chips repository's `devices/ioc4` pages (`byte-lanes.md`, `uart-clock.md`, the register inventory) at `c09ef8ec`; OpenBSD `iof.c` and `com_iof.c` for the UART offsets. The structure follows the `ioc3` crate's console.

**Build and test.** `tools/build -w DIR check` runs the host tests; alone, `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ioc4`.

**Design.** [ip35-nt-platform](../../docs/designs/ip35-nt-platform.md) sections 4.9 and 5.3; [ip35-family](../../docs/designs/ip35-family.md) section 4.
