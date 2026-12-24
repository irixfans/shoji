# chainload/ip35

The Origin 300 shim (also the Origin 350, Fuel and Tezro, which share the IP35 PROM): a big-endian ELF64 that SGI's stock IP35 PROM boots from a
volume header and runs with its ARCS still callable. Product: IP35 node boards (Bedrock, R14000 and later). The flash is the node's boot
flash, two 8 MiB positions behind the Bedrock's boot space; the shim uses position 0.

`boot -f dksc(0,2,8)shim MODE` on the onboard SCSI bus, where MODE is one of:

- `status`: ask the flash for its CFI query, read the mode word, say whether the boot block is installed and the payload byte sum. Changes nothing.
- `install`: save the stock sector 0 into the volume-header file `stock0` and into the flash tail (`0x1b0000`, program-only, finished in place if a
  power loss cut an earlier try short), rewrite sector 0 with the dual-order template and the little-endian stub
  (over unused slots of the vector table, `0x110` to `0x1ff`), and reset the node. The mode word stays big-endian, so the PROM boots again through
  the new first words on its own path.
- `commit`: read the layer, build the record (the PROM's memory configuration and the RAM it describes), program both into the flash tail, clear
  mode-word bit 15 and the credit, clear the PROM's stale restart block and reset the node. The CPUs come up little-endian, run the stub from
  sector 0, which restores the memory configuration, copies the record and layer from the tail into RAM and enters the layer.
- `nt`: not a mode but the same program under a second name in the volume header (`boot -f dksc(0,2,8)nt`): it always commits.
- `roundtrip`: `commit`, then the switch back to IRIX from the stock copy in the flash tail (`nodeflash::install::switch_to_irix`: erase sector 0 and
  program the installed image over it, bit 15 set, block kept), then reset, so SGI's PROM comes up again and the next `nt` is program-only. This runs the
  NT to IRIX rewrite while the CPU is still big-endian. The stage's menu entry "Restart in IRIX" runs it from the little-endian side ([devarc](../../devarc/README.md)); `origin300-switch` does both.
- `restore`: put `stock0` back over sector 0 and reset: the way back to IRIX from the disk.
- `reflash`, `flashcommit`, `flashrestore`: the same three steps for a whole code-area image, up to the 2 MiB the flasher uses (32 sectors). The volume header
  carries the image as `flash` (its exact length is the byte-sum range) and `prev0`, a file of 2 MiB. `reflash` saves the current code area to `prev0` and
  reads it back, writes the image (sector 0 last, a sector erased only when it must be, the node's own configuration record kept) and resets with the mode
  word still big-endian; `flashcommit` clears bit 15 and the credit, program-only; `reflashcommit` does both in one run with one reset at the end (an image with
  no big-endian half cannot be reset into between them; `origin300-le-prom-start`); `flashrestore` writes `prev0` back from any state. A full image replaces the
  stub, the record and layer in the tail and the stock copy there, so the dual-order image has to carry its own.

Every mode that writes the flash first sends the other processors, which idle in the stock PROM's wait loop inside the sector it erases, to a spin loop in RAM through the PROM's launch routine (the call IRIX makes to start a processor, chips `platforms/ip35/prom-restart-blocks.md`), and waits until each has said it arrived.

The reset is the stock PROM's own restart: reset enable 1, then a local and port reset (`6`) at the network interface (chips `platforms/ip35`).

## Sources and ratings

The 64-bit ARCS vector, the doubleword store at eight times the unit address and the 16-bit read at twice it are observed on PROM 6.210 under
QEMU's `origin300`; the flash commands are the sequences the PROM itself uses ([nodeflash](../../crates/nodeflash/README.md)). That the
hardware replays the flash word at a cold reset is **inferred** (chips `platforms/ip35/reset-mode-bits.md`); QEMU models it (commit `9da262fdc5c`). That the
node reset the PROM and IRIX issue is a cold reset for the processors is **inferred**, and the IP35 case is rated an approximation in QEMU's page.
Which byte order a little-endian CPU reads a flash word in is **unknown**: the block is built for the byte reading, which is QEMU's. The tail
past the payload is outside the processor's reset view in QEMU, which is why the stub is in sector 0 and reads the tail through the boot space;
whether the hardware window reaches that far is unknown. `status` has also run on QEMU's `fuel`, `origin350` and `tezro-one-processor` (observed on the model; [ip35-family](../../docs/designs/ip35-family.md#10-what-ran-on-2026-11-26)), and the Fuel's install and commit through to NT's kernel banner. `roundtrip` and `nt` ran on QEMU's `origin300` (`origin300-switch`). Nothing has run on hardware.

## Build and test

`sh chainload/ip35/build.sh OUT` builds `OUT/shim.elf` in the toolchain image. `tools/bootcheck/boot origin300-prom-desktop` runs install and
the `nt` commit and boots NT to the desktop; `origin300-switch` runs install, `roundtrip`, `nt`, the stage's way back, then `reflash` of a stand-in image (SGI's payload with a pattern after it, `tools/bootcheck/reflashimage`) and `flashrestore`, and `nt` once more, with no NT disk. The logic is tested in `crates/nodeflash` and `crates/chainload`.
