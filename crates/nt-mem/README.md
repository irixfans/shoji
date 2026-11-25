# nt-mem

`memcpy`, `memset`, `memmove` and `memcmp` for NT driver images, which link no C runtime. They are
plain byte loops with `#[no_mangle]`. The crate is `no_builtins`, so LLVM cannot turn a loop back
into a call to itself.

The crate defines `memcpy`, so a host test binary must not link it. It is not a default workspace
member.

## Hardware

None. The driver images that link it run on the Indy, Origin and O2 targets.

## Sources

Written here, to the usual C semantics. `memmove` copies backward when the destination is above the
source.

## Build and test

No host tests. The driver images that depend on it build it, in `tools/build images`, which needs the
NT kits. A fault here would show up as a driver fault, not as a failing test in this crate.

Notebook: [shared, 2026-11-23](../../docs/notebooks/shared.md#2026-11-23).
