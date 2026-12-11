# crime

The O2's CRIME system controller (IP32). `gdi` is the O2's head of a display driver DLL ([`crime.dll`](../../drivers/crime-dll/README.md)): GDI's cached mirror drawn onto GBE's tiles by the
rendering engine (solid fills and screen copies, in the crime repository's `devices/re/de-2d-drawing.md` sequences, registers from [`crime-defs`](../crime-defs/README.md)) and by CPU stores of the
mirror into the tiles in doublewords, each in the byte order the rule below gives (`Rule::ram_store`), plus the engine's tile table for a mode. The 16-bit mode uses `BufMode` `0x124` (NetBSD's; `0x104`
left QEMU's screen black). A push of 8- and 32-bit pixels under the reversed rule is the engine's transfer from the mirror through linear table A (the mirror is the miniport's contiguous memory; `IOCTL_FLUSH` writes the rows back from the cache first); 16 bits and the pass-through rule stay on CPU stores. Solid fills (any rectangle) and copies between equal columns go to the memory transfer engine, the sequences NetBSD's console and the kernel's swap use (`devices/re/de-2d-drawing.md`, `devices/mte/mte.md`): a clear or copy through its own byte-column address words, flushed before an idle wait; other copies stay on the pixel pipeline, and `Accel::mte` turns the engine off. The push stays the pixel transfer from a linear table: the pages document the engine's linear-source copies only between host buffers. The display's pixel order is the pages' reading (leftmost pixel at the lowest address, each pixel big-endian: `devices/gbe/gbe.md`, "Tile and pixel layout by depth"), which the stores here already follow. Not done there: lines.
`tex` places OpenGL textures in the engine's 64 KiB tiles and loads the texture TLB; `tri` sets up textured triangles from it (crime repository `2509c71`, `devices/re/memory.md` and `pixel-arithmetic.md`). The head stores a frame's textures into a 32-tile area of the pool, RGBA8 only. `blend` maps GL's blend equation and factors to `Blend.func` (codes 0 to 4, 0 to 12, no destination alpha on the screen) and the head stores it with `DrawMode` bit 10; `tex` has the filter codes (minify 0 to 5, magnify bit 6), GL_CLAMP as clamp-to-edge, the four texture-function codes with `Texture.envColor` for BLEND, and the 16-bit texel pack and read-back. All of these are the shipped library's choices (software expectation); the engine's own rounding is unknown. Not done: the level of detail (only level 0 is held, so the minify codes sent are 0 and 1), stencil, the copy engine's corner cases and the byte rule for a little-endian CPU (refused, see the crime pages), 16-bit texels in the head (it stores RGBA8), textures with a larger side under 8.
`refresh` pushes a linear 8-bit shadow frame buffer into the tiles band by band, for the miniport's clients that draw into memory (Setup, the stock `framebuf.dll`), in the same rule's lanes.
`nt_io` (feature `nt`) is `ld`/`sd` through mapped windows. The crate has the register addresses (ID, CONTROL, INT_STATUS, INT_MASK and
TIMER) and the byte-order rule that the CRIME and MACE bus gives a little-endian CPU. `rule::init` reads the CRIME ID
with one `ld` and picks the rule: a family byte (`0xa` per the specification, `0xb` also accepted) in the low byte is pass-through (a doubleword keeps its value, a narrower access
reaches the register at address XOR (8 - size)), in the top byte reversed (wide registers read back byte-swapped).
Any other value is refused and the caller stops. Each image that uses the crate (the HAL, `macekbd.sys`, `macenet.sys`)
calls `init` before its first register access, because each links its own copy. On the target an access before `init`
panics; host tests get the reversed rule. `CONTROL` bit 11 is the cold reset. The `be32` and `be64` helpers convert
descriptor fields that a device reads from RAM as big-endian.

**Hardware.** CRIME on the O2 (IP32). The windo2 design cites the CRIME 1.5 specification. The HAL reads the
CRIME revision at boot, and that revision selects the error-register offsets. The crate itself does not.

Unsure: which rule the hardware follows. The chips page infers pass-through and the QEMU model implements the reversal;
no hardware read separates them, which is why the rule is read at run time.

**Sources.** The CRIME 1.5 specification, as cited in the windo2 design. The two candidate rules are from the chips page `devices/re/memory.md` (section "CPU access widths and a little-endian processor") and the QEMU O2 pages.

Chips reading repository: `0073fce` for the byte-order section of `devices/re/memory.md`; the rest of this README is unchanged from the design's pin (`815f5956`).

**Build and test.** The crate has tests of its own in `lib.rs` (a fake bus that follows each rule) and `gdi.rs` (the register sequences and the pushed pixels under each rule at each depth) and `refresh.rs` (the shadow's pixels in the tiles under each rule, the band budget):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p crime
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (sections 2 and 3) and
[o2-little-endian.md](../../docs/designs/o2-little-endian.md). The move out of the port crates is in
[shared.md](../../docs/notebooks/shared.md) (2026-11-24).
