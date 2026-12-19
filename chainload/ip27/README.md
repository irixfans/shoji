# chainload/ip27

The Origin 200 and 2000 shim: a big-endian ELF64 that SGI's stock PROM boots from a volume header and runs with its ARCS still callable.
Product: Origin 200 and 2000 node boards (IP27 software platform, R10000 family). The flash is the 1 MiB node boot flash.

`boot -f dksc(0,1,8)shim MODE`, where MODE is one of:

- `status`: read the flash (identifier, mode word, whether the boot block is installed, the payload byte sum). Changes nothing.
- `install`: save the stock sector 0 into the volume-header file `stock0`, stage the little-endian stub in the flash tail, rewrite sector 0
  with the dual-order template and cold-reset. The mode word stays big-endian, so the node comes back on the stock path.
- `commit`: read the layer into RAM and write the saved-data record, clear mode-word bit 15 and cold-reset. The CPU comes up
  little-endian, runs the stub from the flash and enters the layer. `commit` and `flashcommit` first clear the signature of the stock PROM's
  parameter block at physical `0x1000`, which the reset leaves in RAM.
- `restore`: put `stock0` back over sector 0 and cold-reset: the way back to IRIX.

- `reflash`, `flashcommit`, `flashrestore`: the same three steps for a whole code-area image, for the dual-order firmware that replaces SGI's payload
  (up to 917,504 bytes, sectors 0 to 13). The volume header carries the image as `flash` (its exact length is the byte-sum range), and `prev0`
  (`prev1`) as a file the size of the code area. `reflash` saves the current area there and reads it back, then writes the image, sector 0 last, and
  resets with the mode word still big-endian; `flashcommit` clears bit 15; `flashrestore` writes `prev0` back. The node's own configuration record is
  kept. No packer builds such an image yet, so no check runs these modes on this board.

Each mode takes an optional node count, `2`, as in `boot -f dksc(0,2,8)shim install 2`. With it the shim does the same to the second node's flash, which it
reaches through the named node's boot window (node 1, as the PROM numbered it), keeps that node's stock sector in `stock1`, and copies the record and the layer
into that node's RAM, where its own stub looks for them. Without it only the node the PROM runs on is touched. Each node has its own flash and mode word, so a
two-node Origin 2000 needs the count for both nodes' processors to come up little-endian. `commit 2` writes node 1 before node 0, so a refusal on node 1
leaves node 0 big-endian and nothing is reset.

## Sources and ratings

The 64-bit ARCS vector (SPB at `0x1000`, the firmware vector at `+0x40`, 8-byte entries, 64-bit counts and file ids) is observed on 6.156 under
QEMU. The flash window, command set and mode-word record are those of [nodeflash](../../crates/nodeflash/README.md). That the hardware
replays the mode word at a cold reset is inferred (chips `platforms/ip27/dual-boot.md`); QEMU models it (held an earlier change). Nothing has run on hardware.

## Build and test

`sh chainload/ip27/build.sh OUT` builds `OUT/shim.elf` in the toolchain image. `tools/bootcheck/boot origin200-prom-desktop`, `origin2000-prom-desktop`, `origin200-mp-prom-desktop` (two processors) and `origin2000-mp2-prom-desktop` (two nodes, node count 2)
(see its header) run install and commit and boot NT to the desktop. The logic is tested in `crates/nodeflash` and `crates/chainload`.
