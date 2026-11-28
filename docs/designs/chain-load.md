# Chain loading: the shim installs the second firmware

Status: design, with the install half built. The shim, `nodeflash` and the little-endian layer run on QEMU for the Origin 200, Origin 2000 and Origin 300 (an earlier change, now on `sgi-origami`, models the mode-word replay), the Origin 200 on two processors and the Origin 2000 on two nodes included ([section 3.6](#36-two-processors-and-two-nodes)). The Indy route is the existing stub and hook. Not built: the switch from NT back to IRIX that leaves the block installed, the `boot ... nt` switch, the little-endian firmware's return command, and the Origin 200 and 2000 layout that needs the [rebuilt, compressed IP27 PROM](ip27-compressed-prom.md). The little-endian firmware that runs today is the interim ARC stage, not the rebuilt PROM that is the final one ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amended 2026-11-27). Nothing has run on hardware, and the design is not independently reviewed. Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown. Every "observed" is a result of an emulator or a read of a shipped binary, and no emulator result is a result of hardware.

## 1. The model

The owner's decisions of 2026-11-26 and 2026-11-27 ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amended) are that every machine whose PROM can be reflashed in place carries two firmwares, as a DEC Alpha carries SRM and AlphaBIOS:

- a small start-up block that runs in either byte order;
- the big-endian firmware, which runs when the CPU comes up big-endian: our rebuilt PROM built big-endian (identical to SGI's), or SGI's stock PROM until the rebuild is complete;
- the little-endian firmware, which runs when it comes up little-endian: the same rebuilt PROM built little-endian with the ARC library linked in. It has every feature of SGI's PROM, boots NT as one more thing, and alone carries the "powered" badge.

The stored byte-order setting picks the one that runs after a cold reset. On the Origins it is the word at flash `+0x64`, bit 15, which the node replays to the CPU. A CPU's byte order is loaded from that source at a cold reset and nothing writes it from software, so a switch is a flash write and a cold reset.

This note is the part of that model that is built from a big-endian program on a volume header: the **shim is the installer**, run once from disk, like Alpha's firmware-update floppy. After it the machine switches by itself. SGI's prompt takes `boot ... nt` and the little-endian firmware has a matching command back to IRIX. Each flips the setting and resets, once. Ordinary boots never write flash. IRIX to NT clears one bit and is program-only. NT to IRIX sets it, which needs an erase of the sector with the reset code, so that is the dangerous half ([section 5](#5-safety-rules-for-writing-flash), [D-0032](../decisions/D-0032-flash-erase-safety.md)).

**The interim.** No Origin has its rebuilt PROM yet. Until a machine's rebuild is complete the big-endian slot holds SGI's stock PROM and the little-endian slot holds the ARC stage: the bring-up tool's chain-loaded build (`ntarc` with `ip27chain` or `ip35chain`), which sets the hardware up itself and starts NT. The rest of this note describes and measures that interim, and "the console" means the stage in the little-endian slot. The shim, the block, the flash module and the safety rules carry over to the final route. What changes is what sits in the little-endian slot: a whole PROM, not a 72,932-byte stage, which changes the room ([section 3.3](#33-flash-layout-measured), [ip27-compressed-prom](ip27-compressed-prom.md)).

For the start-up block to work the first words of the flash must run correctly in both byte orders and a small little-endian entry must reach the little-endian firmware. That is the dual-order boot block ([section 3.2](#32-the-dual-order-boot-block)). The rebuilt PROMs, which replace SGI's binary in the big-endian slot and the stage in the little-endian one, are in [authentic-firmware](authentic-firmware.md).

## 2. Per machine

| Machine | The mode source | What the installer does | What starts the little-endian side | Rating of the mechanism |
|---|---|---|---|---|
| Origin 300, 350, Fuel, Tezro (IP35) | flash word at node-local `0x18000064`, bit 15, replayed to the CPU at a cold reset | writes the block and a stub into sector 0, and the record, the console and the stock-sector copy into the free tail ([section 3.5](#35-the-origin-300-route)). A whole little-endian PROM does not fit that tail | the block's little-endian arm jumps to the stub, which restores the memory configuration from the tail, copies the console to RAM and enters it | flash write: established; replay: inferred (a board strap is not excluded); the reset is the stock PROM's own restart stores (software expectation); QEMU rates the IP35 replay an approximation |
| Origin 200, 2000 (IP27) | the same word at `+0x64`, replayed at a cold reset | target: both builds of the rebuilt PROM stored compressed, so the code area has room. Today: the block in sector 0, and the console staged in RAM by the shim | the block's little-endian arm jumps to the stub. Today the stub finds the stage in RAM; in the target it enters the little-endian firmware in flash | as above; the layer surviving the Hub reset (RAM route only): unknown |
| Indy, Indigo2 | CPU-board EEROM word 0 (MC bit 15 and R4000 `EndBit` bit 10), re-read by `WR_ST` | the stub calls the PROM's flip routine after moving a RAM bank to physical 0 | the modified PROM chip's hook, which finds the hand-off block in RAM | flip write path: established; `WR_ST` re-reads the EEROM: software expectation; modelled in iris (held) |
| O2 | a mode ROM on the CPU module | none: a stock big-endian PROM cannot run on a little-endian CPU | our little-endian PROM rebuild with the layer in its image, on a little-endian module | module PROM: established as the source; the swap is allowed by ruling 11 as amended |
| Octane | HEART, source unknown | none | the little-endian rebuild, not started | unknown |

The Indy, O2 and Octane are outside the two-firmware model and unchanged by it: the Indy has a socketed chip, and the O2 and Octane a CPU module. The Indy's route is the pattern the Origin's follows: a big-endian program the stock PROM boots, a byte-order change by the machine's own latch, and a hand-off block in RAM.

## 3. The Origin route in detail

### 3.1 What the shim does, in order

The shim is `chainload/ip27` (and `ip35`) and takes one mode argument, so each step is a separate boot and each leaves the node bootable.

1. `status` reads the flash through the Hub's boot window and prints the identifier, the mode word, whether the block is installed and the payload byte sum. It writes nothing.
2. `install` saves the stock sector 0 to the volume-header file `stock0` and reads it back, stages the stub (and on IP35 the record and console) in the flash tail, then erases and rewrites sector 0 with the dual-order template and the commit credit armed. The mode word is still big-endian. The shim then cold-resets and the stock PROM boots through the new first words. A second `status` shows the block installed and the byte sum still zero. **This is the install of the model.** It is run once.
3. `commit` is the IRIX to NT switch: it reads the console into the staging area (RAM, or on IP35 the flash tail), writes the saved-data record beside it, clears the mode word's bit 15 and the credit bit (program-only, no erase, the byte sum is unchanged), checks the flash by reading it back, and cold-resets with `0x81` to the Hub's port reset register. The CPU comes up little-endian. In the model it is what the `boot ... nt` switch does, and SGI's prompt reaches it by booting the shim or, on a rebuilt PROM, natively. Today it is a separate boot after `install`, so the big-endian arm can be tried first.
4. The block's little-endian arm jumps to the stub. The stub finds the saved-data record, checks its magic in either byte order and enters the console with the record's address in `a0`. With no record it parks.
5. The console (`ntarc` built with `ip27chain` or `ip35chain`) installs exception vectors in RAM, puts back the Hub register the shim saved, takes the memory size from the record and checks it with one guarded read at the top, then does what it does at the reset vector: Bridge, ISP1040, the tree, the environment, NT.
6. **The switch back to IRIX is not built.** It is `restore`'s sibling: erase sector 0 and program the installed image over it (the template, bit 15 set, the credit armed again), then reset. It runs from RAM in the little-endian firmware's return command, with the image taken from the stock copy in the tail. `restore` itself puts the saved stock sector 0 over the block and leaves the machine stock.

Observed on QEMU `origin200` with an earlier change and SGI's PROM 6.156 (`-bios` payload), and on the one-node `origin2000` with the same payload and SGI's base I/O PROM (the `io-prom` option): steps 1 to 5 run and the node boots to the logon dialog and the desktop, see [section 8](#8-what-ran). Every mode takes an optional node count: with `2`, steps 2, 3 and 6 are done for node 1's flash as well ([section 3.6](#36-two-processors-and-two-nodes)).

### 3.2 The dual-order boot block

The CPU fetches its first words from the flash at `0xbfc00000`. A big-endian CPU must run the stock reset code unchanged, and a little-endian CPU must reach our stub. The R10000 gives no way to branch on its own order without executing some instruction first, and the hardware's reading of a flash doubleword for a little-endian CPU is unknown (chips `platforms/ip35/dual-boot.md`, "The lane question"). The block is therefore built for a named reading, and the installer takes the reading as a parameter:

| Reading of a flash word `A` by a little-endian CPU | The template | Rating |
|---|---|---|
| the bytes at `A` to `A+3`, least significant first (the byte reading: QEMU's flash model) | the stock `j` and `nop` stay at `0x0`. Read little-endian, the stock `j 0x1fc00800` is `movn $30,$0,$2`, harmless. Two words at `0x8` hold the byte-reversed `j` to the stub, so a little-endian CPU runs the movn, the nop and then the jump. A big-endian CPU has left at the first word | approximation (emulator): the byte reading was QEMU's IP27 model until an earlier change gave it the doubleword reading below; QEMU's IP35 model still gives it. No IP27 check depends on it; hardware unknown |
| the image word at `A` (the node controller follows the CPU's order) | `j` to the stub and a `nop` at `0x0`; the stub opens with `mfc0 Config`, a mask of bit 15 and a branch, so a big-endian CPU jumps on to the stock entry from there | inferred |
| the image word at `A ^ 4` (the controller returns the doubleword unchanged) | the same: the CPU runs the `nop`, then the `j` at `0x4` with the stock `nop` at `0xc` as its delay slot | inferred |

The byte reading is not a hardware mechanism. Nothing held says a node controller swaps the bytes of a flash word for a little-endian CPU, and an instruction fetch moves bits, not bytes: the two inferred readings are the only ones the evidence offers. The route therefore has a build that needs no reading, `Lane::Either`: the jump at `0x0`, and a stub (its order test included) with each instruction in a doubleword of its own and a nop beside it, so a swapped pair still runs the instruction once. The host tests run the whole install and commit under all three readings, as a big-endian and as a little-endian CPU, and show that a block built for another reading does not reach the stub. QEMU's IP27 model (an earlier change, on `sgi-origami`) gives a little-endian CPU the doubleword reading of the node flash (each doubleword unchanged, the byte at offset `X` read from image offset `X ^ 7`), rated inferred in its manual page and pinned by a qtest that fetches and loads from the flash in both orders, so the IP27 layout takes `Lane::Either`. The four Origin 200 and 2000 checks (`origin200-prom-desktop`, `origin2000-prom-desktop` and the two multiprocessor ones) pass on that model, and none depends on an emulator approximation: the stub runs under either inferred reading (observed on QEMU `26d07c743ec`; the CPU-order reading is covered by the host tests, not by a boot). The IP35 layout still names `Lane::Bytes`, because QEMU's Bedrock model still gives that reading and the IP35 stub is built for it only. Which reading is right on silicon is unknown, so the installer refuses to commit unless the reading was chosen on purpose.

The stock PROM keeps a table of `j` words at `0x0` to `0x3f` and re-enters it: a second processor jumps to `0xbfc00010` at the end of its start-up (payload `0x1fc52998` and `0x1fc2af3c`), and `0x1fc188b0` addresses `0xbfc00038`. The word readings' template therefore changes only the two words at `0x0`. An earlier template put chips' ten-word block over `0x0` to `0x27`; on two processors the second one then entered the stock cold-reset code at `0x800` instead of its launch loop and wrote `0x81` to the port reset register, and the node restarted for ever after `Loading BASEIO prom` (observed on QEMU, `origin200 -smp 2`). The byte reading still overwrites the slot at `0x8`, which no instruction in the payload addresses; whether IRIX or the IO6 monitor enters it is unknown.

### 3.3 Flash layout, measured

All numbers are from the shipped payloads under `assets/firmware/6.5.30` and the layouts in `crates/nodeflash`.

| | IP27, PROM 6.156 | IP35, PROM 6.210 |
|---|---|---|
| Flash part | 1 MiB, 16 sectors of 64 KiB, byte-wide (established, 108-0170-001 p. 2-3) | two parts, 8 MB each by the patent; the model has 128 sectors of 64 KiB per position; 16-bit |
| Code area the flasher uses | sectors 0 to 13 (917,504 bytes); sectors 14 and 15 are the PROM's variables and log | the first 2 MiB of position 0 (the flasher refuses more); the PROM's variables are in position 1 at `0x9e0100` |
| Payload | 908,752 bytes (`0xdddd0`) | 1,476,264 bytes |
| **Free in the code area** | **8,752 bytes**, `0xdddd0` to `0xdffff`, erased in the model's template | **620,888 bytes**, `0x1686a8` to `0x1fffff` |
| The byte sum the PROM checks | zero over the first `0xdddd0` bytes (spec-ip27prom-c2), so the tail is outside it | zero over the payload (inferred the same) |
| Block | the first doublewords of sector 0 | the same, stock entry `0x400` |
| Stub | `0xdde00`, 296 bytes with the order test; the record's place `0xddf80` is unused on IP27 | `0x110` to `0x1df` in sector 0, 208 bytes |
| Console | **does not fit**: `ntarc`'s Origin 200 stage is 72,932 bytes. Staged in RAM at physical `0x411000` by the shim, with the 4 KiB record at `0x410000`, inside the 256 KiB the shim reserves | in the flash tail after the record, `0x168800` on, 72 KB of the 620,888 free bytes (11 percent) |
| Stock-sector copy | **does not fit** (65,536 bytes against 8,752) | fits: 65,536 bytes, 10.6 percent of the free tail (not yet staged) |
| Saved data | the record in RAM (a Hub register, the memory the PROM configured) | the record in the flash tail with the console, so it survives the reset |
| Sector erased by the install | sector 0 only | sector 0 only |

The IP27 result is the constraint that drives the target: **the stock payload leaves no room for the console or the stock copy**, so until the PROM is rebuilt and compressed the console has to cross the Hub reset in RAM, and that is the proving route only. Whether RAM contents survive a whole-Hub reset on hardware is unknown (chips `platforms/ip27/dual-boot.md` section 3, "Main memory"); the model keeps them. If they do not, the little-endian stub finds no valid record and parks, which is visible and recoverable. The IP35 family has the room today. The budget for the rebuilt IP27 image is in [ip27-compressed-prom](ip27-compressed-prom.md).

### 3.4 The saved data

The shim saves what the PROM learned that the little-endian side cannot learn another way after the reset:

- the Hub's memory configuration word (`MD_MEMORY_CONFIG`, Hub offset `0x200018`, eight 3-bit bank codes at 23:0), which the console puts back before it sizes RAM. Which registers a whole-Hub reset clears is unknown (inferred: the memory configuration, which the PROM redoes on its second pass), so the list is data in the record, not code. The processor interface's cached-alias size is deliberately not in it: the PROM leaves it at 2 for its own low-memory use, the stage at the reset vector runs with it off, and nothing needs it back.
- the memory ranges the configuration word describes, from which the console takes the RAM size; one guarded read at the top of that size checks it.
- an environment section, empty on the Origin 200: the console keeps its own environment in the base I/O NVRAM, as at the reset vector.

The record is bytes with big-endian fields and a byte sum of zero, so a reader of either order accepts it with byte loads; every single flipped byte is refused by the tests. The inventory (the PROM's configuration tree) is not saved: the console probes the Bridge and the SCSI targets itself.

### 3.5 The Origin 300 route

The IP35 route has the Origin 200's steps (`status`, `install`, `commit`, `restore`; `chainload/ip35`) with three differences, each forced by what a Bedrock node has.

- **The stub is in sector 0, over unused vector-table slots.** QEMU's reset view reaches the length of the payload (1,476,264 bytes) and no further, so nothing past it can be fetched at `0xbfc00000`; whether the hardware window reaches the 4 MiB the PROM rebuild's notes infer is unknown. Everything the processor runs before RAM answers therefore lies inside the payload: the template at `0x8` and a 208-byte stub at `0x110` to `0x1df`, where the 6.210 table holds eight-byte default slots, each the same `jal` into one handler and a `nop` (`0x110` to `0x1ff`; the install refuses any other content there). The stub goes into the same rewrite of sector 0 as the template, so the one erase is still the only one. The payload byte sum stays zero: the adjust word's balance byte takes the difference.
- **The memory configuration is restored by the stub.** A node reset leaves no RAM answering until the Bedrock's configuration word is written, so the stub stores the doubleword the shim saved (the first register of the record) before it touches RAM. Both processors run the stub and store the same value; the console parks the second one as at the reset vector.
- **The record and console live in the flash tail.** The shim programs a 4 KiB record page and the console at `0x168800`, outside the byte sum. A later IRIX to NT switch refreshes the record in its own sector, an erase that is not of the boot sector, and does it before clearing bit 15, so a power loss there leaves the CPU big-endian. The stub reads them through the node-local boot space (uncached xkphys, the window the PROM itself reads the flash through), copies 256 KiB of it to RAM at `0x410000` and enters the console at `0xa0411000` with the record's address in `a0`. Nothing depends on RAM surviving the reset.

Two more stores in `commit`: the PROM's restart parameter block signature at physical `0x1000` is cleared, so a second processor does not follow a restart block the reset made stale; and the reset is the stock PROM's and IRIX's own restart, `1` to the network interface's reset enable and `6` to its port reset.

QEMU's machine writes its topology's mode word and adjust word over the loaded flash when it starts, so a flash file that a first run left little-endian comes up big-endian in the next run and has lost the commit credit. A word programmed at run time is replayed at every later cold reset of the same run, and that is all this route needs: install, reset, commit and reset are one run. The overwrite stands in for the board's node EEPROM record, which QEMU does not model.

### 3.6 Two processors and two nodes

The Origin 200 has one node with two processors; the Origin 2000 has one processor on each of its nodes in the two-node deskside the checks use. A node has one flash and one mode word, so the two cases differ in whose flash must change.

**Two processors on one node (`origin200-mp-prom-desktop`).** The other processor idles in the stock PROM's launch loop, which runs from the node flash, so `install`, `commit` and `restore` first halt every other processor of the nodes they write by clearing its `PI_CPU_ENABLE` bit (the stock PROM halts processors the same way, a software expectation). Without that, a fetch while the part erased or programmed returned flash status as instructions: the processor fell into the PROM's diagnostic mode and the install stopped after `stub staged` (observed on QEMU: the processor crashed in each of three traced installs, and the install stalled in 5 of 30). The `0x81` store resets the Hub, both processors take the cold entry and each replays the node's one flash word, so both come up little-endian and run the stub, which is the same bytes for both. The console's start code parks the second processor, and the HAL releases it through the restart block the console builds. Observed on QEMU: with the kernel running both processors read Config bit 15 clear, the banner says `2 System Processors`, and winmsd lists CPU 0 and CPU 1. That the Hub reset reaches processor B and replays the same word are the inference of risk 1, not more.

**Two nodes (`origin2000-mp2-prom-desktop`).** Each node board carries its own flash and mode word, and a processor's order comes from its own node's word. With the shim as it was (node 0 only), QEMU restarted every node on the Hub reset write, node 0 came up little-endian and ran the console, but node 1's processor came up big-endian from its unchanged flash and never joined, and the desktop did not appear in the 25 minutes the run allowed. The fix is the node count: `install 2` and `commit 2` repeat the flash work for node 1 and copy the record and the console into node 1's RAM, because node 1's stub looks for them in its own RAM at the same physical offsets. Node 1's start code sees it is not the slot-1 node, waits for node 0's processor to number its Hub and for the restart block, and is released by the HAL. With it the check passes: `2 System Processors [256 MB Memory]`, winmsd lists CPU 0 and CPU 1, System Properties reads 262,144 KB.

| Step | Rating |
|---|---|
| Node 1's flash is reached through the named node's boot window (Hub special space, `0x3000_0000` plus the node number above the 4 GiB node stride; read back on QEMU as a flash that answers with the same part identifier) | software expectation (Linux and OpenBSD headers give the node offsets); QEMU models it; what hardware does with a flash write through it is unknown |
| Each node's processors replay their own node's flash word | inferred (as risk 1, per node); QEMU models it per node |
| One `0x81` store to node 0's Hub resets node 1's processors too, so node 1 replays its word | approximation: QEMU restarts the whole machine on any port reset with bit 0; on hardware bit 0 resets the Hub's own node and bit 7 carries a warm reset over the link, and whether a warm reset replays the word is unknown (risk 13) |
| Node 1's RAM keeps the copy of the record and console across the reset, with node 1's memory configuration | unknown on hardware (risk 3 for a second node); the model keeps both |
| Clearing `PI_CPU_ENABLE` halts the other processors before a flash write, and the `0x81` reset starts them again | software expectation (the stock PROM halts processors this way); QEMU halts the processor on its own thread and its restart enables every processor; whether a real Hub's reset sets the enable again is unknown |
| Node 1's stub and start code reach the restart block and the HAL starts the processor | observed on QEMU (same code as the reset-vector route) |

`commit 2` writes node 1's flash before node 0's, so a refusal on node 1 leaves node 0 big-endian and nothing is reset. A refusal on node 0 after node 1 was written leaves node 1 little-endian with the stock PROM on node 0: nothing resets until the next power cycle, and `restore 2` puts both stock sectors back. A node whose erase was interrupted can be reflashed from the other with the stock PROM's own `flash` command, so a two-node machine is installed and switched one node at a time.

## 4. The flash module

`crates/nodeflash` erases and programs the node flash from the shim. It is the AMD command set the shipped PROMs drive (read from 6.156 and 6.210; no data sheet is held): reset `0xf0`, autoselect or CFI query to identify the part, unlock `0xaa`/`0x55`, program `0xa0`, sector erase `0x80` then `0x30`, done when a read returns the data written. IP27 writes a doubleword at eight times the unit address and reads packed bytes; IP35's 16-bit units use the same eight-byte write stride.

```text
driver::{autoselect, cfi_is_amd, read, program, verify, erase_sector, rewrite_sector}   over a Bus (write, read, delay_us)
install::{stage, install, commit, restore, is_installed, payload_sum}                    over a Layout (IP27, IP35)
bootblock::{template, apply_template, template_present, stub_words, encode_le_words}
image::{has_record, mode_word, is_big_endian, arm_commit, commit_little_endian, restore_big_endian, byte_sum}
model::Model   the part as a state machine, with power-loss and stuck-part faults (feature `model`, and in tests)
```

`install` takes a closure that receives the stock sector 0 before the erase and may refuse; the shim uses it to save the sector in `stock0` and read it back. `commit` refuses unless sector 0 carries the template and the armed credit, the stub in the flash is the one it was asked to start and the payload sum reads zero. A refusal is a named error and the flash is untouched. The sector size and count of a `Part` are the model's; the erase unit of the fitted part is unknown ([D-0032](../decisions/D-0032-flash-erase-safety.md)).

The byte-sum rule: the PROM requires the payload's byte sum to be a multiple of 256. Clearing mode-word bit 15 lowers the sum by `0x80`. A program-only change cannot raise anything, so `install` arms a credit, a set bit `0x80` in the record's adjust word, and rebalances the adjust word's last byte to hold the sector's sum, and `commit` clears the credit and bit 15 together (`2 x 0x80`, a multiple of 256). The switch back to IRIX has to arm the credit again, which is why it is a rewrite of the installed image and not a bit set. The adjust word is the one SGI's flash tools rewrite for this purpose (chips `platforms/ip35/reset-mode-bits.md`, step 2 of "Setting the next reset's byte order").

## 5. Safety rules for writing flash

The aim is that no step leaves a node that cannot boot, except an erase of the sector the CPU boots from, which cannot be made safe and is made short. Install does one. So does every switch from NT back to IRIX.

1. **Identify before writing.** Autoselect (IP27) or the CFI query (IP35) must name a part the stock PROM's own probe accepts, or nothing is issued but the query.
2. **Read before erasing.** The stock sector 0 is read, checked for the `ip27conf` record and a zero payload byte sum, saved to `stock0` on the boot disk (and, on the IP35 family, to the flash tail) and read back. A refusal at any of these leaves the flash untouched (a test cuts the closure's answer and checks that no erase was issued). The new sector image is built and its sum checked in RAM before the erase is issued.
3. **Program-only where possible.** The stub goes into erased tail space, outside the byte sum. The commit clears bits only. Neither can change the payload. A program that would turn a 0 into a 1 is refused before its cycle.
4. **One erase, of the smallest unit, back to back with its program and verify.** Sector 0 today (64 KiB in the model; the fitted part's erase unit is unknown, and a smaller one would shorten the window). A power loss during it leaves a one-node machine unbootable until the part is reprogrammed outside it. Program and verify follow with no other work between. A layout whose sector 0 holds only the block and the record programs about a kilobyte, so the erase dominates. The window is one sector erase plus the programming, a few seconds on a 64 KiB sector (an estimate; no part timing is held), against the 15 to 20 seconds of SGI's own flasher over 14 sectors (also an estimate). The host sweep cuts power at every cycle near the edges of each phase and one in 509 between, and shows sector 0 is stock for every cut outside that window. It covers the install and not yet the switch back to IRIX.
5. **Warn first.** Before the install, and before the little-endian firmware's return command erases, the program says that a power loss in the next seconds needs external reprogramming on a one-node machine. The user's instructions say to run it with the machine on mains and nothing else running.
6. **Verify before the reset.** `install` and `commit` read back and compare what they wrote and the payload sum. The reset is a separate store the shim issues only after both passed, and `install` leaves the mode word big-endian, so its reset reboots the stock PROM through the new block and proves the big-endian arm.
7. **Keep a recovery path.** The stock sector is on the boot disk (`stock0`, and `stock1` for node 1) and, on the IP35 family, in the flash tail; `restore` rewrites it. Neither recovers an interrupted erase, because nothing can run to use them. A two-node Origin 2000 can reflash a node from the other with the stock PROM's own `flash` command. A single-node machine whose erase was interrupted has no software recovery. It is the same exposure any reflash has.
8. **A little-endian side that fails must be visible.** The stub parks in a loop when the record is missing or damaged, and the console prints its refusals; a mode word that disagrees with the CPU keeps SGI's own `0xb4` check in the stock PROM and nothing here hides it.

## 6. The Indy

The Indy's stub and hook are the first chain loader and are unchanged in behaviour: [indy-firmware-handoff](indy-firmware-handoff.md) is their record. They moved into `chainload/ip22` and onto the shared crate: the ARCS client trait and the staging (`load`, `sibling_path`, `swap_words`) replace the stub's own copies, and the constants the stub, the hook and the layer share are `chainload::ip22`. The PROM patch file built from the hook is byte for byte the one before the move (`prom-patch.txt`, sha256 `2a6a74dc...`), the hook's host tests run on it, and `indy-desktop` is the proof that the stub still works. The iris model of the real EEROM write and `WR_ST` is another run work; no iris code is touched here.

## 7. Risks and unknowns

| # | Risk or unknown | Rating | What settles it |
|---|---|---|---|
| 1 | The mode word is replayed at a cold reset; a strap would make the stock PROM stop with `0xb4` on a cleared bit | inferred | a cold start with a changed word on hardware, or the Hub specification |
| 2 | Which lane order a little-endian CPU sees for a flash word. The IP27 build is `Lane::Either`, which runs under both inferred readings, so it does not depend on the answer; QEMU's IP27 model gives the doubleword reading (inferred). The IP35 layout and QEMU's Bedrock model still use the byte reading | unknown | an instruction fetch by a little-endian CPU, or the Hub specification |
| 3 | RAM keeps the console across the Hub's whole-node reset (IP27 RAM route only; not in the target) | unknown | a run on hardware; the model keeps it |
| 4 | Which Hub registers a whole-node reset clears (the memory configuration is restored, others are not) | inferred | the PROM's second pass in full, or the specification |
| 5 | The `0x81` store is a cold reset for the processors. On IP35 the cold-reset store is not read; the PROM's `softreset` is a soft reset that keeps the order | software expectation (IP27), unknown (IP35) | the IP35 PROM's reset paths, read in full |
| 6 | The fitted flash part's command set beyond the sequences the PROM uses; erase and program times; **the erase unit of the sector holding `+0x64`** | software expectation (commands), unknown (unit, times) | the part's data sheet from a board, or the PROM's flash routine read in full |
| 7 | The vector-table slots the template overwrites are never entered by IRIX or the IO6 monitor | unknown | IRIX boot under the installed block (not run) |
| 8 | The caches after a cold reset are in no known state and the console, like the reset-vector stage, never initialises them; the R10000's Config.K0 is not touched | approximation (emulator has none) | a hardware run, or a cache initialisation in the console |
| 9 | Interruption of the erase of sector 0, at install and at every switch back to IRIX (section 5, rule 4) | established (flash physics, SGI's own warning) | not removable; shortened by the erase unit and by what the sector holds |
| 10 | The stub runs on every CPU of the node that comes out of reset, the console's CPU-number check parks the others, and node 1 needs its own flash written and its own copy of the record and console | observed on QEMU: two processors on one node, one on each of two nodes | hardware |
| 11 | The IP35 reset: the stock PROM's reset enable and local and port reset stores are a cold reset for the processors, and the Bedrock replays the flash word then; QEMU rates the replay on IP35 an approximation | software expectation (stores), inferred (replay) | the IP35 reset paths read in full, or a hardware run |
| 12 | The IP35 stub and the vector-table slots it replaces (`0x110` to `0x1df`) are never entered by the stock PROM, IRIX or the IO monitor, and the hardware's reset window reaches the sector 0 bytes it executes. The IP35 stub is built for the byte reading only | unknown | IRIX boot under the installed block (not run), or the Bedrock specification |
| 13 | A Hub reset reaches the other node's processors with a cold entry that replays their flash word. QEMU restarts every node on the `0x81` store; the hardware describes bit 0 as the Hub's own node and bit 7 as a warm reset over the link | approximation (emulator), unknown (hardware) | the Hub specification, or a store to each node's own port reset as OpenBSD does (bits 1 and 0 per node), which the shim does not do |
| 14 | The switch back to IRIX is not built and its power-loss sweep is not run | not done | the sweep over the installed-to-big-endian rewrite on the model |
| 15 | The Origin 200 and 2000 have no room for the console and the stock copy until the PROM is rebuilt and compressed | measured (8,752 bytes free) | [ip27-compressed-prom](ip27-compressed-prom.md) |

## 8. What ran

Recorded in the [origint notebook](../notebooks/origint.md#2026-11-26-chain-loader). In short, on QEMU `origin200` with an earlier change (`c87301e9ed5`), SGI's 6.156 payload and the console from this tree, and then on the one-node `origin2000` (deskside topology, io6g base I/O with SGI's I/O PROM, a RAD4-KM in the PCI carrier):

- `status`, `install`, a stock reboot through the new first words with the byte sum still zero, `commit`, and the little-endian console's boot to the desktop.
- The same route on the Origin 2000: the stock CPU PROM brings up the base I/O PROM and its menu, `dksc(0,2,8)` lists the volume header, the shim installs and commits, and `origin2000-prom-desktop` reaches the desktop and the proof screens. The Origin 2000's node flash is the same 1 MiB part and 6.156 payload, so the layout, the stub and the byte sum are the same.
- Host: `nodeflash` 35 tests (the part, the byte sum, the block under three lane readings, power loss at every phase, the IP35 layout and stub), `chainload` 23, `vhdisk` 7, the Indy hook's 5.

The Origin 300 ran the same way (`origin300-prom-desktop`, QEMU `b5d0e2ed2da`, PROM 6.210; [ip35 notebook](../notebooks/ip35.md#2026-11-26-chain-loader)). The Fuel ran `status`, `install`, a stock reboot and `commit`, and its little-endian console reached NT's kernel banner; `status` also ran on the Origin 350 and the one-processor Tezro. QEMU's `fuel` wires no interrupts for head E's slots, so the desktop is not reached ([ip35-family section 10](ip35-family.md#10-what-ran-on-2026-11-26)). The two-processor Origin 200 (`origin200-mp-prom-desktop`) and the two-node Origin 2000 (`origin2000-mp2-prom-desktop`, node count 2) ran the same way on QEMU `c87301e9ed5` ([section 3.6](#36-two-processors-and-two-nodes), the [origint notebook](../notebooks/origint.md#2026-11-26-two-processors-and-two-nodes-on-the-chain-loader)). All of this is the model only.

Not run: hardware, the switch back to IRIX with the block left installed, IRIX under the installed block, a four-node or larger Origin 2000 or an Onyx2, install and commit on the Origin 350 and Tezro, the IP35 route under the lane-neutral build, and the Indy chip under iris after this change beyond `indy-desktop`.

## 9. Divergences from SGI's firmware and from hardware

| # | Divergence | Rating |
|---|---|---|
| 1 | Sector 0 of the node flash is rewritten with a dual-order first block and a changed mode word and adjust word | the point of the route; flash write established, replay inferred |
| 2 | Four vector-table slots are replaced under two of the three lane readings, one under the byte reading | unknown effect |
| 3 | The console lives in RAM across a Hub reset (IP27 RAM route) | unknown on hardware; leaves with the compressed PROM |
| 4 | IP35 only: the block is built for the QEMU Bedrock model's byte reading, which no evidence ties to hardware. The IP27 block is the lane-neutral build and carries no such divergence | approximation |
| 5 | The little-endian side runs with BEV clear and its vectors in RAM, because the flash vectors are the stock PROM's big-endian code | by design |
| 6 | `install` and `commit` are separate boots today; the model has the install once and the switch from either OS | by design |
| 7 | `stock0` on the boot disk and the copy in the flash tail are recovery copies of sector 0; SGI's tools keep none | by design |
| 8 | IP35: the stub replaces 26 default slots of the vector table in sector 0 (`0x110` to `0x1df`) | unknown effect |
| 9 | IP35: the record and console are read through the boot space, not fetched, because QEMU's reset view ends at the payload | approximation (emulator view) |
| 10 | Two nodes: node 1's flash is rewritten the same way through the named node's boot window, and the record and console are copied into node 1's RAM | software expectation (window), unknown (RAM across the reset), see section 3.6 |
