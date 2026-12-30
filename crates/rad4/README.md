# rad4

The PsiTech RAD4 display card: the mode table (13 modes, 32 bits a pixel, the pixel clock each PLL pair gives from a 33 MHz reference, and mode 9 not offered because its clock lies between two PLL ranges), the timing words, the IBM RGB561 RAMDAC sequences and the plane mask. The PLX 9060 bus interface is in BAR0, and BAR2 holds the 8 MiB frame buffer and the board registers. `drivers/rad4` wraps the crate as the VideoPort miniport `rad4.sys`, under stock `videoprt.sys` and `framebuf.dll`.

**Hardware.** The RAD4 (PCI `12d1:0104`) for the Origin 200, and the RAD4-KM (`12d1:0105`) for the Origin 2000 carrier. The crate defines the RAD4-KM ID but nothing here drives it. Revision not recorded.

**Mode 9 stays refused.** Its record (PLL bytes `0xac`, `0x1c`) gives 64.23 MHz with range code 2, which the data sheet starts at 65 MHz, while code 1 ends at 64 MHz. The data sheet states no VCO window, tolerance or lock behaviour, the shipped driver writes the bytes with no range check and waits for no lock, and no start-up path selects the mode (only `rad4setres 9` or an EEPROM record already holding index 9 does), so whether the PLL locks there is unknown (psitech 22e2de0, `devices/rad4/modes.md`). The mode is listed again when a source settles it.

**Observed.** On QEMU's Origin 200, the desktop runs at 1280x1024 and 32 bits a pixel, drawn straight into BAR2 through a Hub big window (2026-11-24 notebook). All 12 offered modes ran on 2026-12-30 (`origin200-rad4-modes`: each set from NT, read back and scanned out at its size). The Origin 2000's RAD4-KM in the carrier ran the same 12 the same day, with the same results (`origin2000-rad4-modes`).

**Unsure.**
- BAR sizes on a real card are unknown. The model's sizes are an approximation.
- The crate's notes say the register sequences come from "the psitech repository's reading" of PsiTech's IRIX driver, release 1.3k. I did not check that repository.

**Sources.**
- That reading of PsiTech's IRIX driver.
- The PLX 9060 and IBM RGB561 data sheets, as the crate's header cites them.
- PsiTech's owner's guide, release 1.3, from the Library cache, for the Origin 200 and Origin 2000 slot rules.

**Boot text.** `display` is the board as a boot text head: the display node's data (`SGI-RAD4`, the frame buffer's address in the Hub's I/O space and the mode), the frame buffer as a `hal_display::linear::Surface`, and `IoBus`, which lets the firmware stage run `start` through the KX window. The Origin 200's HAL draws its blue boot text through it ([design](../../docs/designs/hal-boot-display.md)); `BOOT_MODE` is the mode the stage programs and `rad4.sys` returns to for a bug check.

**Display driver head.** `gdi` is the board as a `gdi-core` `Chip`: a CPU push of dirty rectangles to the 32-bit frame buffer, every other call punted, a `Path::Punt` reference that never stores, separate BAR2 load and store counters, and the STOP rule (the boot mode's registers written again, the plane mask opened, no board reset). `gdi::Window` is the frame buffer mapping a DLL stores through, refusing every other access. [`drivers/rad4disp-dll`](../../drivers/rad4disp-dll) is the DLL ([design](../../docs/designs/graphics-rad4.md)).

**Build and test.** `tools/build -w DIR check` runs the 24 host tests.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 4.8 and 5.5. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-24.
