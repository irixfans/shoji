# D-0017: Visual Workstation port: translate SGI's HAL and drivers by the spec route

- Date: 2026-11-24
- Decided by: owner (replan ruling 25)
- Status: in force; the vixnt work is a separate effort

## Context

The x86 Visual Workstation 320 and 540 use SGI's shipped `halborg` HAL, which includes a Microsoft-origin half NT 4.0 and Windows 2000 need, plus SGI's display and OpenGL drivers.

## Decision

Those are translated to Rust by the firmware route: shipped binary, then a spec in our words, then Rust. Raw decompiler output is never committed. Ruling 24 still governs the MIPS ports. The port directory is `vixnt`.

## Alternatives rejected

Copying the shipped binaries' structure.

## Consequences

The `vixnt` directory does not exist in this repository yet. Plans for it live with the VisWS effort.

## Links

- [replan section 10.1](../plans/replan.md)
- [AGENTS.md, Sources](../../AGENTS.md)
