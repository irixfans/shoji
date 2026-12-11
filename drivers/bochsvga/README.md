# bochsvga

`bochsvga.sys`, a VideoPort miniport for QEMU's `VGA` card (PCI `1234:1111`, the Bochs VBE "DISPI" interface), under stock `videoprt.sys` and `framebuf.dll`.

**An emulated-device driver.** The card exists only in QEMU. No SGI machine has it, nothing here describes a real card, and no machine's only display is this one: every machine that uses it as a bench display also has, or is meant to have, its authentic display card as the default. The service and file are `bochsvga`, its own entry in the OEM Setup tree and its own INF ([oemsetup.inf](oemsetup.inf)), so it never stands in for another driver's name.

**Modes.** Every resolution from 640 x 480 to 2560 x 1600 (the list in `crates/bochsvga`) at 8, 16, 24 and 32 bits that fits the card's video memory, the frame buffer BAR and the maxima the card reports. 800 x 600 at 16 bits is mode 0, which is what the Setup answer files ask for. 8-bit modes are palette driven with the 8-bit DAC. 4-bit (planar) and 15-bit are not offered.

**Frame buffer.** BAR0 is 16 MiB by default. The HAL places a BAR of 2 to 16 MiB through a Hub big window and a wired page and the driver maps all of it, as `rad4.sys` does; a card built with a smaller `vgamem_mb` still works with the modes that fit it.

**Status.** Written and host-tested (`crates/bochsvga`, against a model of QEMU's register clamping); the miniport builds. The earlier single-mode `originfb.sys` ran an Origin 200 and 2000 to the desktop at 800 x 600 x 16; this one has not run on a guest. Modes other than that one, and 24-bit under `framebuf.dll`, are software expectation until a guest shows them.

Build: `tools/toolchain/ctr $W sh /src/drivers/bochsvga/build.sh` with the kits in `$W/kits`.

Sources: QEMU `sgi-origami` `docs/specs/standard-vga.rst`, `include/hw/display/bochs-vbe.h` and `hw/display/vga.c`.
