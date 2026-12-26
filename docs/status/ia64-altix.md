# Altix (IA-64)

[Status overview](README.md)

Windows Server 2003 on SGI's Itanium Altix machines. **Paused** on 2026-11-28, at the project owner's request. Three firmware proofs ran on QEMU's `altix350` model. Windows Server 2003's setup loader starts, prints nothing and stops. No Windows code has run on any Altix, real or emulated.

Last checked against the notebooks on 2026-11-29. The [Altix notebook](../notebooks/sintwo.md) has no entries from 2026-11-29. Its last entry is the pause on 2026-11-28.

## Plan

Target Windows Server 2003 SP2 for Itanium, Enterprise Edition, first on the Altix 350. It was chosen because it is the last NT 5.x release for Itanium and has a desktop with System Properties and winmsd. XP 64-Bit Edition is the workstation alternative for the Prism.

- **Firmware.** SGI's stock PROM stays as it is. A small EFI driver of ours, `sintwo.efi`, loaded by SGI's own boot manager, fills in what the firmware does not publish: a usable DSDT, the I/O SAPIC, and possibly an SMBIOS table.
- **Interrupts.** Allocated through SGI's firmware call, as Linux does.
- **Code.** The HAL, the EFI driver and the drivers are written in Rust. Microsoft's IA-64 linker, run under Wine, links the drivers.
- **Graphics.** A PCI VGA card first. The Prism's ATI graphics are the later goal.
- **Order.** Tables, then Microsoft's loader at the EFI shell, then the kernel, then the HAL and drivers. The Altix 350 comes first, then the Prism, then the other Altix machines.

## What has been done

- **Tables.** A Rust EFI program dumps the ACPI and SAL tables that SGI's firmware publishes. The DSDT it finds is header only. Recorded with a [boot log](../notebooks/sintwo/p1-tables-20261128.boot.txt) and a rendered text screen. The screen is the console text drawn in a font, not a screen capture:

  ![The EFI tables dump, drawn from the console text](../notebooks/sintwo/p1-tables-20261128.png)

- **A Rust program at the EFI shell.** A Rust EFI application prints at SGI's EFI shell on the model ([log](../notebooks/sintwo/efi-hello-20261128.boot.txt)).
- **Driver linking.** A Rust kernel driver links with Microsoft's IA-64 linker and passes the image check. Windows has not yet loaded it.
- **The loader.** `setupldr.efi` from the Server 2003 CD starts at the EFI shell and prints nothing. It never reaches its version check. The CPU sits in SGI's firmware in a loop of nested TLB faults, one trace showing 53,793 of them before the run was stopped. Logs: [SP1](../notebooks/sintwo/p2-setupldr-sp1-20261128.boot.txt) and [RTM](../notebooks/sintwo/p2-setupldr-rtm-20261128.boot.txt). The screen:

  ![setupldr.efi at SGI's EFI shell, stopped](../notebooks/sintwo/p2-setupldr-20261128.png)

- **Where it stalled.** With our small boot shim in place, the loader gets one call through, `LocateHandle` for the block I/O protocol. That call returns "buffer too small" with a size of 16, and the loader makes no second call. The [pause entry](../notebooks/sintwo.md#2026-11-28-paused-before-the-second-locatehandle-was-explained) records this and the static reading of the loader that followed.

Not yet shown: any Windows code past the loader's start, the SMBIOS table, any HAL, any driver running under Windows, or the Altix 350 display.

## What blocks it

- **Paused.** The project owner paused the work on 2026-11-28. No session has resumed it.
- **The second `LocateHandle` call.** Why the loader makes no second call is not explained. The likely cause is a failed memory allocation between the two calls, but that is a guess. Nothing confirms it.
- **The model.** The shim has not been tested with two processors, nor with the RTM disc, nor on a newer build of the model. The next run must rebuild the model and trace the loader's allocation calls.
- **Missing model parts.** A dump command for the TLB and translation registers is missing. The protection-key registers have not been checked against the manual.
- **No HAL.** Windows needs a custom HAL. The Altix has no interrupt controller that Windows knows, and interrupts are stores into SHub registers. The HAL is not written.
- **No hardware.** Nothing has run on real Itanium hardware.

## Evidence

- [Tables dump, boot log](../notebooks/sintwo/p1-tables-20261128.boot.txt), [tables dump, with the DSDT and SAL screen](../notebooks/sintwo/p1-tables-dsdt-sal-20261128.png).
- [setupldr.efi, Server 2003 SP1 log](../notebooks/sintwo/p2-setupldr-sp1-20261128.boot.txt), [RTM log](../notebooks/sintwo/p2-setupldr-rtm-20261128.boot.txt).
- [Rust EFI program, boot log](../notebooks/sintwo/efi-hello-20261128.boot.txt).
- [Altix notebook](../notebooks/sintwo.md) and [design](../designs/sintwo-nt-platform.md).
