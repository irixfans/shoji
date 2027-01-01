# The translated Octane PROM

## 2026-12-31: first link and boot

sgi-retools `a83f0c6ad6cd`, chips `f49bc8105733`, SGI's 4.17 image, big-endian, `--diagnostic` with the `boot` and
`menu` recordings. Of 1864 units, 1089 pass the check, 525 pass on recorded calls, 17 as far as neither returns, 183
differ and 50 are unchecked; all are taken as passing. QEMU `bd78d032e02e`, `-M octane -m 512M`, `-d int`. No image
reaches the console.

1. The translated reset routine runs with no stack: the first exception is a store to 0xfffffffffffffff8 at
   0xbfc12024. Fixed by the hand-written reset entry.
2. A first memory bring-up in one Rust function saved registers on the missing stack at its second instruction.
   Split into steps that the entry calls in turn; their disassembly has no `sp` and no call. That held at the linked
   image's opt level only (at 1 to 3 one step saved ten registers); `hand_ip30` now runs the reset with no stack at
   each level. That image, with stand-ins for SGI's three routines, sizes QEMU's 512 MiB (bank word 0x814f0000).
3. With the reset entry the machine sizes its memory and reaches SGI's main start-up, then takes the trap for `setjmp`.
   Fixed with the runtime's `setjmp` and `longjmp`.
4. chips gives IP30's `setjmp` no prototype, so 11 units declare it with another pointer type and do not compile, the
   bad-address probe among them: with the units as generated there are 39 traps and the boot stops at that probe's
   (0x9fc71270). For the next step only, those declarations were edited in the build directory, leaving 29 traps.
5. Then: a data bus error at 0x9fc5bc18 reading 0x900000001f024000. SGI's PROM catches that with exception vectors
   that `0x9fc6e470` copies out of its own code (0x9fc4ef3c to 0x9fc4f0b0), which our image does not carry, so the RAM
   vector at 0x80000180 jumps to an address with no memory. This is the open blocker.

Still needed for it: a hand-written `0x9fc6e470` that installs vectors to an entry of ours, and that entry with SGI's
handler (`0x9fc4e710`, which does not type-check yet) so an armed `setjmp` buffer is returned to. The crate also has no
RAM for `.bss` yet: the link puts it above SGI's data, which here is flash.
