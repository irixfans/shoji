# rad4

`rad4.sys`, a VideoPort miniport for the PsiTech RAD4 (PCI `12d1:0104`) and the RAD4-KM (`0105`, the card PsiTech sold for the
Origin 2000; its keyboard and mouse controller is not driven) under stock `videoprt.sys` and `framebuf.dll`. The mode table, timing words and register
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
order, clears the visible frame buffer (colour and overlay open, `rad4::plane`) and leaves the plane mask at `0x00ffffff`. 12 of the board's 13 modes are offered: mode 9
(1024 x 768 at 60 Hz) asks for 64.23 MHz with range code 2, which starts at 65 MHz, and code 1 ends at 64 MHz, and whether the PLL locks in that gap is unknown, so it is not listed
(the others keep their indices)
(sync on green, negative polarities, `rad4setres`'s defaults). No hardware pointer, interrupt, DMA, EEPROM or flash.

What the registers do beyond what the IRIX driver writes is unknown (the psitech repository grades each fact), and a real
card has not been seen: the sync option bits, the banks' depth, the PLL's lock at mode 9's range code and the plane mask's
effect on the overlay byte are the open ones.

The card is found on whichever PCI bus `videoprt` names: bus 0 on the Origin 200 (slot 5) and bus 1 on the Origin 2000, where
the card sits in the XIO PCI carrier behind a second Bridge (the stage describes that Bridge as a second `PCI` node, which is
what makes `videoprt` ask). The access ranges are requested with the device id the scan found, since the RAD4-KM's is not the RAD4's.

Run: `tools/bootcheck/boot origin200-desktop` (a RAD4 in slot 5 of QEMU's `origin200`) and
`tools/bootcheck/boot origin2000-desktop` (a RAD4-KM in the PCI carrier of QEMU's `origin2000`).
