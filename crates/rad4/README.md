# rad4

The PsiTech RAD4 display card: the mode table (13 modes, 32 bits a pixel), the timing words, the IBM RGB561 RAMDAC sequences and the plane mask. The PLX 9060 bus interface is in BAR0, and BAR2 holds the 8 MiB frame buffer and the board registers. `drivers/rad4` wraps the crate as the VideoPort miniport `rad4.sys`, under stock `videoprt.sys` and `framebuf.dll`.

**Hardware.** The RAD4 (PCI `12d1:0104`) for the Origin 200, and the RAD4-KM (`12d1:0105`) for the Origin 2000 carrier. The crate defines the RAD4-KM ID but nothing here drives it. Revision not recorded.

**Observed.** On QEMU's Origin 200, the desktop runs at 1280x1024 and 32 bits a pixel, drawn straight into BAR2 through a Hub big window (2026-11-24 notebook). The other 12 modes have not been run. The Origin 2000 carrier has not been run.

**Unsure.**
- BAR sizes on a real card are unknown. The model's sizes are an approximation.
- The crate's notes say the register sequences come from "the psitech repository's reading" of PsiTech's IRIX driver, release 1.3k. I did not check that repository.

**Sources.**
- That reading of PsiTech's IRIX driver.
- The PLX 9060 and IBM RGB561 data sheets, as the crate's header cites them.
- PsiTech's owner's guide, release 1.3, from the Library cache, for the Origin 200 and Origin 2000 slot rules.

**Build and test.** `tools/build -w DIR check` runs the 11 host tests.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 4.8 and 5.5. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-24.
