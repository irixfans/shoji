# Onyx 350 (IP35)

[Status overview](README.md)

Windows NT 4.0 on the SGI Onyx 350, in emulation (QEMU). **On QEMU's `onyx350` model, NT reaches a logged-in desktop on one processor through SGI's PROM 6.210 and our chain loader.** Nothing has run on an Onyx 350, and the model is a test bench, not evidence of what the machine does.

Last checked against the notebooks on 2026-12-03 ([entry](../notebooks/ip35.md)).

## What works now

- **`shim status` on the model** runs and reports the flash and mode word the shim expects (observed on the model, 2026-12-03; [console](../notebooks/ip35/2026-12-03-onyx350-shim-status.boot.txt)). The mode word is the model's own, so nothing is known of hardware's (*approximation*).
- **A one-processor desktop.** Check `onyx350-prom-desktop` passed 2026-12-03 and again 2026-12-18 on a fresh Setup disk (`bootcheck: onyx350-prom-desktop: ok`; `onyx350-stop` passed the same day and ends on the HAL's STOP line on the IOC4 console): the chain loader, NT's uniprocessor kernel, a logon, then System Properties and winmsd ([boot log](../notebooks/ip35/2026-12-03-onyx350-prom-desktop.boot.txt)). The model is `onyx350,topology=onyx350-ip53` (four R16000, 8 GiB). The display is QEMU's VGA stand-in and the keyboard the IOC4's PS/2 port, as on the Origin 350. The screens read `MIPS-R14000` and `SGI-IP35`, not an Onyx 350: the stage and HAL do not tell the two boards apart (observed):

  ![System Properties on the Onyx 350 model](../notebooks/ip35/2026-12-03-onyx350-prom-desktop-sysdm.png)

- **The Origin 350 did not regress** on the same build: `origin350-prom-desktop` and `origin350-mp-prom-desktop` both passed.
- **The Origin 350's own checks** (four processors, network, four-processor Server) pass on `main`; see its [status page](ip35-origin-350.md).

## NT Setup on the model, 2026-12-12

`onyx350-setup` (8 GiB, four R16000) had stopped in text mode: right after the kernel banner the kernel bug-checked with `STOP: 0x0000000A (0xC003C088, 0x00000008, 0x00000000, 0x8012D5F0)`, IRQL_NOT_LESS_OR_EQUAL. **Fixed in `be5d9a63`; the check passes.** It was not NT's image-mapping race and not the 8 GiB board. The HAL probed PCI functions 1 to 7 of the NEC USB card at head 0 device 2 itself, and function 3 does not answer. The read took a bus error, and NT's R10000 data-bus-error path decodes the faulting load and ends in `MmGetPhysicalAddress` on a garbage address (kernel disassembly and a RAM dump taken at the stop; the Origin 350 has no such card, which is why it never stopped). The stage now probes under its guarded read and publishes the answering functions in version 8 of the platform block, and the HAL reads only those. `b09a815b` keeps the guest's RAM at a bug check on the IP35 checks so the next one is diagnosable.

- **The Bedrock port.** The stage reads the Bedrock's widget from its widget control register and prints it (`Bedrock at widget 0xb (read from its widget control register)`); the model's Onyx 350 answered `0xb` in both boots of `onyx350-return` (2026-12-18, QEMU `cf00f64c5de`, observed on the model). The bench build `a6d4df441a5` predates the QEMU change that enters the crossbar at port 11 on the Onyx 350 (`40c5f1a8241`) and its PROM trace wrote `0xa` ([trace](../notebooks/ip35/2026-12-03-onyx350-pic-direct-map-writes.trace.txt)); the stage no longer carries a constant. A published PROM trace of a graphics module, whose Onyx 350 identity is inferred, shows `0xb` too (*observed*, hardware).
- **Identity in the guest.** The stage names the board from the L1's brick type and prints `IP53 (Onyx 350)` here (the model answers `8`; the Origin 350 answers `7` and prints `IP53 (Origin 350 or Onyx 350)`), with the CPU from the processor id (R16000). No physical Onyx 350 L1 reply is captured, so the letter is the model's.
- **The USB card.** QEMU places the NEC uPD720101 at head 0 device 2. The stage describes it as the keyboard and pointer when built with `usb-input`, and the check `onyx350-usb` (with its Setup `onyx350-usb-setup`) is written, not run. Which port holds the keyboard on hardware is unknown. The desktop above needed no USB.
- **Four processors on the Onyx 350** (step 5): not run on this model.
- **The captured PROM.** The captured module reports PROM 6.211; the model runs 6.210.
- **Graphics.** The desktop uses the VGA stand-in. The InfiniteReality4 pipe at widget 10 has an NT path: `onyx350-kona-desktop` (2026-12-18, stage route) logs on and draws the desktop through it at 1280 x 1024 x 32; the V12 and the PROM route with a pipe have none yet (GFX-VP-05, GFX-KN-09).
- **Switch to IRIX and back.** `onyx350-return` passed 2026-12-18 (one run, QEMU `cf00f64c5de`): NT's `os_type.exe` sets irix, the HAL rewrites the flash and puts both PIC heads back, SGI's PROM boots the published IRIX image from SCSI id 3 to its login prompt, and the shim's commit brings NT back to the logon. PIC Control bit 9's sense is inferred, so the pass shows agreement with the model.
- **Hardware.** No Onyx 350 is in the project's hands.

## Evidence

- [Notebook entry, 2026-12-03](../notebooks/ip35.md), with the logs and screens beside it.
- Design: [IP35 family, section on the Onyx 350](../designs/ip35-family.md).
