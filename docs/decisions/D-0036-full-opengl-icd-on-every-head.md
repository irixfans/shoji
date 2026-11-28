# D-0036: Hardware OpenGL on every SGI head is a full installable client driver

- Date: 2026-11-27
- Decided by: owner
- Status: in force; nothing built

## Context

The graphics design offered software OpenGL everywhere, one mini client driver experiment on the O2 and no installable client driver. The owner asked for hardware OpenGL on every head. Era research ([nt-opengl-icd-era](../research/nt-opengl-icd-era.md)) shows how NT 4.0 and Windows 2000 hardware OpenGL drivers were built, that the escape framework is Microsoft's published one, and that vendors with their own geometry or rasteriser moved from the mini client driver to the installable client driver.

## Decision

Every SGI head except the RAD4 gets a full OpenGL installable client driver: a user-mode DLL with the whole OpenGL 1.1 implementation, answered kernel-side by the head's display DLL (the escape handler and the pixel-format and swap hooks) and its miniport. Microsoft's software OpenGL stays only as the fallback for pixel formats and states the board lacks. No mini client driver is built.

## Alternatives rejected

Software OpenGL only; a mini client driver (the board's geometry cannot be used through it); an ICD on one head only.

## Consequences

The ICDs share a GL core crate with per-head back ends, as Microsoft's kit and SGI's driver are organised. The GL core's size and the GL command streams (documented in the RE repositories as IRIX sends them) set the schedule; each head's ICD follows that head's display DLL. A head's ICD also needs the microcode or firmware its desktop needs. Whether the MIPS `opengl32` loads an ICD is unknown until a probe runs.

## Links

- [graphics section 5](../designs/graphics.md#5-opengl)
- [nt-opengl-icd-era](../research/nt-opengl-icd-era.md)
