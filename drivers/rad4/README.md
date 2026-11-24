# rad4

`rad4.sys`, a VideoPort miniport for the PsiTech RAD4 (PCI `12d1:0104`; the RAD4-KM `0105` is matched too, without its
keyboard and mouse controller) under stock `videoprt.sys` and `framebuf.dll`. The mode table, timing words and register
sequences are in [`crates/rad4`](../../crates/rad4) and run on the host; this crate is the VideoPort glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/rad4/build.sh
```

Design: BAR0 (128 bytes, the PLX 9060 registers) and BAR2 (16 MiB: the frame buffer in the bottom 8 MiB, the board
registers above) come from `VideoPortGetAccessRanges` and `VideoPortGetDeviceBase`. The HAL reaches BAR2 through a Hub
big window and the odd page of its wired pair and returns a pointer, so `framebuf.dll` draws straight into the card (no
shadow, no push) at 32 bits a pixel with red in bits 23:16. `HwInitialize` writes the bus interface and the RAMDAC's
general set-up; each mode-set programs the PLL and the three horizontal and the vertical timing banks in the driver's
order, clears the visible frame buffer and leaves the plane mask at `0x00ffffff`. All 13 modes of the board are offered
(sync on green, negative polarities, `rad4setres`'s defaults). No hardware pointer, interrupt, DMA, EEPROM or flash.

What the registers do beyond what the IRIX driver writes is unknown (the psitech repository grades each fact), and a real
card has not been seen: the sync option bits, the banks' depth, the PLL's lock at mode 9's range code and the plane mask's
effect on the overlay byte are the open ones.

Run: `tools/bootcheck/boot origin200-desktop` (a RAD4 in slot 5 of QEMU's `origin200`).
