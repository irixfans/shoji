# Where our firmware path departs from SGI's and IRIX's

As of 2026-12-20, shoji `main` `b6739f8a6`, against chips `9e01d76a8` (`software/firmware/`; item 15: 2026-12-21, chips `0f1117da`). This is a read-only audit: nothing was run for it, and it has not been independently reviewed. Items 2, 3, 4 and 5 were fixed on 2026-12-21 (item 5 only on the little-endian PROM routes) and their sections say how; the rest of the page is the audit as written. Facts about SGI's PROMs and about what IRIX does come only from the chips pages named in each item, never from the IRIX source tree. Where chips has nothing, the item says unknown. Ids such as FW-IP27-04 are rows of [the firmware gap list](gaps/firmware.md). Grades are chips's three: **established** (read in the shipped binary or a published header; what the hardware does with it is at best inferred), **inferred**, **unknown**.

Items 13 and 14 were fixed and rewritten on 2026-12-21 with runs, so those two entries are no longer part of the read-only audit; the other items stand as audited.

The ruling of 2026-12-20: we follow IRIX. SGI's PROM stays running and available, and NT's hardware abstraction layer (HAL) and our loaders call the PROM's own services the way IRIX does, instead of replacing or patching around them. This page lists every place found where the firmware path does something else, says whether a real constraint forces it or we chose it, and gives the IRIX-faithful fix with its size and the checks that would prove it.

## Count

Fifteen departures. Four are required today (items 1, 8, 11, 12); items 1, 11 and 12 go away when a little-endian rebuild finishes, and item 8 stays. Five are required only on the interim chain-loader route or only in part (3, 6, 7, 9, 10). Three were our own choice with nothing forcing them (2, 4, 5), and all three are now fixed. Items 13 and 14 were our own choice and were fixed on 2026-12-21, item 13 except one check and item 14 only in part (see their entries). Item 15 was rewritten on 2026-12-21 against chips `0f1117da`, which reads IRIX's restart, halt and power-off on every board: the Origin, Indy, Indigo2 and Octane HALs now follow it, and the O2's restart stays on the CRIME reset (its entry says why).

"Required" means a hardware or format fact that cannot be changed from our side: a big-endian PROM service cannot be called from a little-endian CPU, the 1 MiB Origin node flash cannot hold two PROMs as SGI stores one, NT reads its parameter block at a fixed address. "Choice" means we lay it out that way for convenience and a different layout would work.

Two routes exist, and the split between them decides most rows. On the **chain-loader route** SGI's big-endian PROM runs first, our installer rewrites the node flash, and a reset restarts the processors little-endian into our stub: after that reset none of the PROM's code runs, so nothing in it can be called. On the **little-endian PROM route** our own rebuilt PROM (`ip27/prom`, `ip35/prom`, feature `nt-handover`) runs little-endian from the start, so its services are callable. The IRIX-faithful fixes below are for the second route. The first stays as it is until the second works on every machine.

## Ranked fixes

Ranked by what each unblocks per unit of work. Sizes: S is a day or two, M under two weeks, L several weeks, XL a program of its own that already has a plan.

| Rank | Items | Fix | Size |
|---|---|---|---|
| done | 4 | Move the layer's data, stack and permanent pages out of the PROM's reserved low memory | M |
| done | 3, 2 | The HAL starts processors through the PROM's launch call; the hand-over and the layer stop starting and parking them | M |
| 3 | 14 | Done 2026-12-21 in part: the cause is found and the seeding dropped; the model's missing cross-sector case is open | S to M |
| 4 | 13 | Done 2026-12-21 except `o2-blank-iso-setup`, which needs a disk write path through the PROM first | S |
| done | 5 | Keep the PROM's exception vectors until the kernel installs its own; done on the little-endian PROM routes, the O2 block stays ours | S |
| 6 | 15 | Done except the O2: the Origin boards, Indy, Indigo2 and Octane follow IRIX's restart, halt and power-off. The O2's restart waits on what the rebuilt PROM keeps at its re-entry | S |
| 7 | 6 | The layer takes memory size, node numbers and inventory from the PROM instead of probing | L |
| 8 | 7 | Full-image flash with our start-up block, so the chain loader no longer patches SGI's sector 0 | L |
| 9 | 1, 11, 12 | Little-endian rebuilds of the base I/O monitors, the Indy and Indigo2 PROMs, and the Octane PROM | XL each |

The first two rows were done in that order, because a processor left in the PROM's launch loop reads its block from memory the layer used to overwrite. Item 8 has no fix and is kept.

## The items

| # | Machine | Where | Kind | Fix size |
|---|---|---|---|---|
| 1 | Origin 200, 2000, Onyx2; Origin 300 family | `ip27/prom/src/boot.rs:3069`, `ip35/prom/src/baseio.rs:243` | Required today | XL |
| 2 | Origin 2000 (two nodes) | `ip27/prom/src/handover.rs:954` | Choice | S, superseded by 3 |
| 3 | Every multiprocessor Origin | `ip27/prom/src/handover.rs:408`, `devarc/src/ip27.rs:165`, `devarc/src/ip35.rs:388`, `crates/arcfw/src/restart.rs`, `ip27/hal/src/exports.rs:1060`, `ip35/hal/src/smp.rs` | Mixed | M |
| 4 | Origin family | `devarc/link-ip27-chain.ld:5`, `devarc/src/ip27.rs:28`, `devarc/src/ip35.rs:98` | Choice | M |
| 5 | Origin family | `devarc/src/ip27.rs:777`, `crates/arcfw/src/fw.rs:319` | Choice, one part required | S |
| 6 | Origin family | `devarc/src/ip27.rs:920` and the IP35 stage | Mixed | L |
| 7 | Origin family (chain route) | `crates/nodeflash/src/bootblock.rs:192`, `chainload/ip27`, `chainload/ip35` | Mixed | L |
| 8 | Origin 200, 2000 | `tools/pack/ip27pack.py`, `ip27/prom/unpack` | Required | none |
| 9 | Every machine | `crates/arcfw/src/env.rs`, `crates/arcfw/src/flashlog.rs`, `devarc/src/ip22.rs:889` | Mixed | S |
| 10 | Indy, Indigo2 | `tools/pack/ip22dual.py` | Mixed | S |
| 11 | Indy, Indigo2 | `ip22/prom/src/le.rs`, `mcinit.rs`, `newport.rs`, `handover.rs` | Required today | XL |
| 12 | Octane, Octane2 | `ip30/prom/src` reset path and hand-over | Required today | XL |
| 13 | O2 | `tools/bootcheck/boot`, `tools/bootcheck/checks/o2-*.toml`, `devarc/src/o2.rs` | Choice, fixed except one check | S |
| 14 | O2 | `crates/arcfw/src/env.rs`, `devarc/src/o2prom.rs`, `tools/bootcheck/o2prom-image.sh` | Choice (workaround), fixed in part | S to M |
| 15 | All five HAL families | `reset.rs` in `ip22/hal/src`, `ip27/hal/src`, `ip30/hal/src`, `ip32/hal/src` and `ip35/hal/src` | Choice on the Origin families, open elsewhere | S |

### 1. The base I/O monitor is not loaded

**IRIX and SGI.** The CPU PROM ends by loading a second program, the base I/O PROM monitor, and the monitor is what installs the firmware interface IRIX uses: the firmware parameter block at `0x1000`, the two call vectors at `0x2800` and `0x2c00`, and the global data area at `0x11000` (chips `software/firmware/ip27/firmware-handoff-structures.md`, established for the shipped images). It also walks the SCSI adapters and rebuilds the hardware inventory (`docs/designs/baseio-prom-pipeline.md`).

**What we do.** The little-endian build replaces that load with `enter_layer`, which copies the ARC layer into RAM and jumps to it (`ip27/prom/src/boot.rs:3069`, `ip35/prom/src/baseio.rs:243`). The layer then builds its own parameter block and tree.

**Why.** The monitor is one 64-bit big-endian program (`ip27/baseio/README.md`) and a little-endian processor cannot run it. Both little-endian PROM builds say so in the comment at the call. Required today.

**Risk.** The call vectors, global data area and inventory never exist on this route, so nothing of IRIX's firmware interface is there to call. It is also the reason the layer carries its own SCSI and PCI drivers (item 6).

**Fix.** Finish the little-endian rebuild of both monitors and let the PROM load the monitor the way it does today. The Origin 200 and 2000 monitor has 1,025 of 1,806 functions left and 662 still as SGI's instructions in assembly; the Origin 300 family's has all 3,110 as assembly and is big-endian only (`docs/status/gaps/firmware.md`, FW-IP27-02 and FW-IP35-02). The Origin 200's little-endian monitor alone is 268,418 bytes as LZMA, larger than the roughly 130,000 idle flash bytes the packed image leaves, so it needs the compressed dual image of item 8 first (`ip27/prom/README.md`, packer section). The little-endian monitor's `Execute` must also accept a little-endian program, the inverse of SGI's rule (`docs/research/arcs-vs-nt-arc.md`). Proof: `origin200-le-prom-desktop`, `origin2000-le-prom-desktop` and the Origin 300 family's PROM checks, with the console showing the monitor's banner and `Option?` before NT starts.

### 2. The hand-over starts only a node's own other processor

**IRIX and SGI.** The kernel starts every other processor, on every node, by calling the PROM's launch routine once per processor with a node number and a slice (chips `software/firmware/ip27/cross-node-boot-checks.md`, "Launching the other processors", and `software/firmware/ip35/prom-restart-blocks.md`, "What the IRIX kernel does with it"; both established, the second from a scan of the IP35 kernel object). A launch to another node is an uncached store through the node-addressed alias.

**What we do.** `Board::others` returns the boot node's other slice and nothing else (`ip27/prom/src/handover.rs:954`; IP35's at `ip35/prom/src/handover.rs:947` returns the node's other fitted positions, which is complete only because the Origin 300 family has one node). On a two-node Origin 2000 with one processor per node the list is empty, node 1's processor stays in the PROM's loop, and NT starts with one processor: `origin2000-mp2-le-prom-desktop` failed on 2026-12-20 with "processor 1 not started: its restart block is not ready" (`docs/status/gaps/firmware.md`). I read the cause from the code and that record; I did not run it.

**Why.** Nothing forces it; the function was written for one node.

**Fix.** The narrow fix is to list every numbered node's processors (S). The faithful fix makes the list unnecessary: item 3.

**Fixed 2026-12-21, by item 3.** The hand-over no longer starts anyone, so `Board::others` is gone and the HAL launches each processor on its own node. Not shown on two nodes until the PROM's own two-node failures were fixed: `origin2000-mp2-le-prom-desktop` stopped before NT, in the PROM's memory test after "PROM version mismatch (NASID 0 vers 6, NASID 1 vers 116)", on trunk `15fc4af0c` as with this change. The cause was four plain reads of cells that SGI-order callees had filled (`ip27/prom/tools/test_vector_read_cells.py`): the neighbour Hub's NI scratch registers in discovery, the module NIC in the main routine (which also made both nodes advertise one NIC, so discovery found one node), the link register in `wait_link_partner`, and the L1 record's node number (node 1 read 0x100, addressed a node that does not exist and took an exception). The check now passes on the PROM route with `processor 1 started on node 1, cpu A through the PROM` and `2 System Processors [256 MB Memory]` (also rebased on trunk `6c0f760a2`).

### 3. The hand-over starts processors, and the layer parks them

**IRIX and SGI.** A processor waits in the PROM's launch loop until the kernel launches it, then runs the kernel's entry. The kernel calls the launch routine at vector slot `0xbfc00038` with `(node, slice, entry, argument, stack, global pointer)` and then waits for the started processor to mark itself present (chips pages above; the launch table and the call are established in the shipped images). OpenBSD's multiprocessor kernel calls the same slot (chips `firmware-handoff-structures.md`). A waiting processor reads its launch block from node memory at `0x2400` plus a per-slice stride that it reads from the directory at `0x2000`.

**What we do.** Before entering the layer the hand-over launches the other processors itself (`handover.rs:408`, `launch` at line 961), waits for each to take its request, and the layer's start code parks them on ARC restart blocks it builds (`devarc/src/ip27.rs:165`, `devarc/src/ip35.rs:388`, `crates/arcfw/src/restart.rs`). NT's `HalStartNextProcessor` finds a ready block and sets a start bit in it (`ip27/hal/src/exports.rs:1060`, `ip35/hal/src/smp.rs`). The PROM's launch routine is used once, at the wrong time; the HAL never calls it.

**Why.** The layer overwrites the launch blocks and the directory as soon as it runs (item 4), so a processor still in the PROM's loop would fault. Commits `ec7c36275` and `0ef51c7de` show it: the Origin 300 and Origin 200 reached NT with one processor until the hand-over waited for each launch to be taken. The restart-block scheme is the layer's, built for the chain-loader route, where the reset sends every processor back to our stub and the PROM's loop no longer exists. On the little-endian PROM route nothing forces it: choice. On the chain route it is required.

**Risk.** Two processors can park or launch in the wrong order (the race those commits fixed). The two-node failure in item 2 is the same design.

**Fix.** On the little-endian PROM route: the hand-over launches nobody and the layer does not park. `HalStartNextProcessor` calls the launch slot with the processor's node and slice, its own start stub as the entry, and waits the way the kernel does (slots `0x40` and `0x48`). The stub takes over what the layer's park code does on arrival: the PROM leaves a launched processor with BEV set, FR, CU1 and KX on, its own TLB entries, and no stack (chips `prom-restart-blocks.md`, "What a processor looks like when it arrives"). The HAL's processor table comes from the node and slice list, not the layer's restart-block chain, so it needs another source (item 6). The restart blocks stay behind the chain-loader feature. That the HAL can issue the call from NT's kernel context (64-bit registers, KX on, a sign-extended slot address) is inferred; the HAL already makes 64-bit Hub accesses, and the PROM's own caller does the same in its own code. Needs item 4 first.

**Proof.** `origin200-mp-le-prom-desktop`, `origin2000-mp2-le-prom-desktop`, `origin300-le-prom-desktop` and `origin350-le-prom-desktop` show the processor count NT reports; the chain-route checks `origin200-mp-prom-desktop`, `origin2000-mp2-prom-desktop` and `origin300-prom-desktop` must still pass. Host tests: a recorded HAL call with the six arguments, and a hand-over test that its launch log is empty (the mock in `handover.rs` already records launches).

**Fixed 2026-12-21.** On the little-endian PROM route the hand-over leaves every other processor in the PROM's loop. `HalStartNextProcessor` on the IP27 and IP35 calls the launch slot (`crates/mmio/src/launch.rs`) with the processor's node and slice, the restart block's address as the argument and a start stub as the entry, then polls the state slot (`0x48`) until the request is no longer posted. Before the call it reads the node's directory and the processor's launch block, which the PROM keeps big-endian, and launches only a block holding the loop's signature with its go word clear, waiting up to 10 s for the loop to write it; a node without the directory is never launched. The stub (`mmio_launched`) loads `a0` and the entry from the restart block as the layer's park code did, clears Cause and sets Status to CU1 alone; on the IP27 it first turns off the Hub's cached alias, which the PROM leaves on. Each processor's place still comes from our own reading, not from the PROM's inventory: on the IP27 from the layer's restart-block table, which the layer fills from the Hub's processor-present bit and the numbered nodes; on the IP35 from the lowest fitted position (Bedrock's processor-present registers) not yet taken. Chips does not say which field of a configuration-graph processor entry holds the slice, so reading the PROM's inventory waits on that page. The launch-block check is the PROM-side guard: a slice whose block the loop has not written is not launched.

The chain-loader route keeps its own mechanism, because after the shim's Hub reset nothing of the PROM runs and there is no loop to call. The layer's start code parks each processor on its ARC restart block and marks it ready, and the HAL sets the start bit, as before. On that route the layer also clears the boot node's directory signature, since the stock PROM's stale directory would otherwise send the HAL to a loop that no longer exists. The HAL tells the routes apart that way: a ready restart block is started as before, and a block that is not ready is launched through the PROM only when the boot node's directory is present. The stand-alone stage (the Setup checks) has no directory either and behaves like the chain route.

Whether NT's start stub runs on a processor the PROM launches: yes, on both families. On the IP35 the old hand-over already launched processors into the layer's park code, so arrival with BEV, FR, KX and the PROM's TLB entries was known to work; `origin300-le-prom-desktop` on this change reports two processors with nothing but the HAL's launch starting the second (again after a review change to the IP35 HAL's order of reads). On the IP27, `origin200-mp-le-prom-desktop` reports "processor 1 started on node 0, cpu B through the PROM" and two processors (again on the later trunk), `origin2000-mp2-le-prom-desktop` launches node 1's processor through the PROM, a launch across nodes, and the chain route's `origin200-mp-prom-desktop` still starts its second processor from the restart block. The other routes still start every processor after the change: `origin2000-mp2-prom-desktop`, two nodes on the chain route, starts node 1's processor; `origin300-prom-desktop` (chain) and `origin300-desktop` (stand-alone stage) report two processors.

### 4. The layer's pages sit on PROM-owned memory

**IRIX and SGI.** The PROM owns the low pages. On the Origin 200, by chips's map: exception handlers at `0x0`, the parameter block at `0x1000`, the hardware directory at `0x2000`, launch blocks at `0x2400`, call vectors at `0x2800` and `0x2c00`, the non-maskable-interrupt handler at `0x3000`, the configuration graph at `0x4000` (48 KB), the global data area at `0x11000`, and first free memory at `0x19000` (`firmware-handoff-structures.md`, established for the shipped images). On the IP35 family chips records the directory at `0x2000`, launch blocks at `0x2400 + 0x100 * slice` and the inventory pointer at `0x30000` (`prom-restart-blocks.md`, `prom-baseio-io9-init.md`); its full low-memory map is unknown to me.

**What we do.** The layer's data, bss, permanent pages and stack run from `0xa0002000` to `0xa0060000` (`devarc/link-ip27-chain.ld:5`, shared by every chain build), and its memory list calls pages 2 and 3 firmware-permanent and pages 4 to `0x60` firmware-temporary, which ARC lets NT reuse once the loader has exited (`devarc/src/ip27.rs:28`, `1119`; `devarc/src/ip35.rs:98`, `109`). That covers the directory, the launch blocks, both call vectors, the interrupt handler, the configuration graph and the global data area.

**Why.** The layer was built for the chain loader, which restarts the node and finds nothing of the PROM's in memory, and the hand-over reuses it so "the layer cannot tell the routes apart" (`ip27/prom/src/handover.rs` header). Choice. The staging area at `0x410000` is clear of all of it.

**Risk.** It is what broke the launch loop (item 3) and it makes every PROM structure unusable to NT or to a later return path. Whether anything of IRIX's returns through them is unknown.

**Fix.** Link the layer's data and stack in the staging area beside its code, report the PROM's pages with the PROM's own descriptors, and keep the HAL's reads of page 2 and 3 (the environment page, the platform block, `ip35_irix_entry`) pointed at the new place. The layer's link script has an assert that permanent data ends by `0xa0004000`; it moves with them.

**Proof.** A host test that no layer section lies inside the PROM's reserved ranges; a guest check that the directory, launch blocks and call vectors hold the PROM's bytes when NT's loader starts (read from the guest with the monitor); then the desktop checks above.

**Fixed 2026-12-21.** The Origin 200, 2000 and 300 family chain builds link with `devarc/link-origin-chain.ld`, which asserts that the layer's data stays above `0x82000`. The little-endian PROM's hand-over adds one firmware-permanent range for its own low memory to the saved-data record (`PROM_PAGES` in `ip27/prom/src/handover.rs` and `ip35/prom/src/handover.rs`), and the layer reports those pages to NT as firmware-permanent, on every node of an Origin 2000. The chain loader's record has no such range, so on that route NT gets the pages as before (the Origin 300 family keeps `0x2000` to `0x20000`, where other processors' uncached low stores land) and the layer clears the boot node's directory signature, since nothing of the PROM runs there. Node memory as NT's loader sees it on the little-endian PROM route:

| Physical range | Owner and type | Source for the PROM's part |
|---|---|---|
| `0x0` to `0x1000` | the PROM's (item 5); the layer borrows `0x0` to `0x1ff` only while it probes hardware and gives them back before it starts NT's loader | |
| `0x1000` to `0x2000` | NT's parameter block, written by the layer (item 5); the PROM left nothing there on the Origin routes | |
| `0x2000` to `0x19000` (Origin 200, 2000) | the PROM, firmware-permanent: directory `0x2000`, launch blocks `0x2400`, call vectors `0x2800` and `0x2c00`, interrupt handler `0x3000`, configuration graph `0x4000` (48 KB), global data `0x11000`, spools `0x12000`; first free memory `0x19000` | chips `software/firmware/ip27/firmware-handoff-structures.md` |
| `0x2000` to `0x40000` (Origin 300 family) | the PROM, firmware-permanent: directory `0x2000`, launch blocks `0x2400 + 0x100 * slice`, call vectors `0x2800` and `0x2c00`, interrupt handler `0x3000`, processors 1 to 3's handlers and stacks at `0x8000`, `0x10000` and `0x18000`, global data `0xb000`, error spools `0x20000`, configuration graph `0x30000` (64 KB); first free memory `0x40000` | chips `platforms/ip35/address-map.md` |
| to `0x82000` | free to NT; the layer keeps clear of the debuggers' stacks there (`0x25000` to `0x33000` on the Origin 200, `0x4c000` to `0x6c000` on the Origin 300 family, same chips pages) | |
| `0x82000` to `0x84000` | the layer's permanent pages: environment page, platform block, ARC restart blocks | |
| `0x84000` to `0xe0000` | the layer's data and bss, exception stack top `0xd0000`, stack top `0xe0000`, firmware-temporary | |
| `0x410000` to `0x450000` | the saved-data record and the layer's code, firmware-permanent | |
| `0x450000` to `0x4e0000` | the Origin 300 family's way back to IRIX (`irix` builds), firmware-permanent | |

The cost is 92 KiB per node on the Origin 200 and 2000 and 248 KiB on the Origin 300 family, where NT's banner says 255 MB instead of 256 MB; `origin300-le-prom-desktop`, `origin350-le-prom-desktop` and `tezro-le-prom-desktop` expect that. The guest check that the PROM's bytes survive was done once by hand (QEMU monitor reads of `0x2000` and `0x2600` after NT started, 2026-12-20), not as a stored check.

### 5. The layer replaces the PROM's exception vectors and the parameter block

**IRIX and SGI.** The PROM leaves its exception handlers at `0x0` and the firmware parameter block, with the ARCS signature, at `0x1000`; IRIX's kernel installs its own handlers (chips `firmware-handoff-structures.md`).

**What we do.** The layer writes its own handlers over `0x0`, `0x80`, `0x100` and `0x180` and runs with BEV clear (`devarc/src/ip27.rs:777`), and it clears the PROM's signature at `0x1000` and writes its own block there (`crates/arcfw/src/fw.rs:319`; the chain shims clear it before their reset, `chainload/ip35/src/main.rs:379` and `chainload/ip27/test_clear_spb.py`, and the Origin 300 family's HAL invalidates it on restart, `ip35/hal/src/reset.rs`).

**Why.** On the chain route the vectors in flash are big-endian code and unusable, and a stale signature sent a second processor to a dead restart block (`docs/designs/chain-load.md` section 3.6). NT reads its parameter block at `0x80001000`, so the block's address is required; its owner could still be the PROM's. The vectors are choice on the little-endian PROM route.

**Fix.** On that route keep BEV set until the kernel installs its handlers, and write the NT parameter block in place of the PROM's with the PROM's block saved first. Proof: the desktop checks, plus a check that a non-maskable interrupt reaches the PROM's handler before the kernel starts, which has never run.

**Fixed 2026-12-21, on the little-endian PROM routes of the Origin 200, 2000, Origin 300 family, Indy, Indigo2, Fuel and Tezro.** The layer no longer leaves its own vectors behind. It saves the PROM's words in the four vector slots, writes its stub in them for its guarded probes (bus-error-tolerant reads of PCI slots, RAM sizing; the PROM's flash handlers cannot resume a faulting probe, so this window is forced), and just before it starts NT's loader writes the PROM's words back and sets Status.BEV again (`crates/arcfw/src/vectors.rs`, `fw::return_vectors`; it prints `vectors: the PROM's words back, BEV on`, which every `*-le-prom-desktop` check expects).

What a probe of the unchanged code showed at the layer's entry on the Origin 200, the Origin 300 and the Indy little-endian half: physical `0x0` to `0x1ff`, `0x1000`, `0x1800` and `0x2800` all read zero, and Status was `0x24600080` (Origin) or `0x20400000` (Indy), BEV set. So our PROM runs from its flash vectors and installs no RAM handlers, and on the Origin routes it never loads the base I/O monitor (item 1) that writes SGI's parameter block, so there is no PROM block there to keep. The change therefore restores what the PROM left (zeros, BEV on) and the parameter block stays NT's, which NT reads at `0x80001000` and needs in 32-bit entries where the Origin family's IRIX block has 8-byte ones (`docs/research/arcs-vs-nt-arc.md`). NT's kernel writes its own Status and vectors when it starts, so nothing of ours is left for it to trip on.

What stays ours because something forces it: the chain-loader route (SGI's flash vectors are big-endian code a little-endian CPU cannot run); the guard window above; and on the O2 the parameter block, which the rebuilt PROM keeps word-swapped in SGI's order while NT's loaders read it in native order with NT's own vector numbering (`crates/arcfw/src/o2cpu.rs`). The O2 layer already left exception page 0 alone and took the general and TLB vectors from the PROM. The Octane route (`ip30chain`) was not part of the ruling and is unchanged. Not done: the check that a non-maskable interrupt reaches the PROM's handler before the kernel starts.

After landing (`c931a7ea3`), one run each on QEMU `e37f28b74fa3` passed `origin2000-le-prom-desktop`, `onyx2-le-prom-desktop`, `origin350-le-prom-desktop` and `onyx350-le-prom-desktop`, and the checks on the other routes the change does not touch (see [the gap lists](gaps/firmware.md)). Before landing, `origin200-le-prom-desktop`, `origin300-le-prom-desktop` and `indy-le-prom-desktop` passed with it.

### 6. The layer repeats the PROM's hardware set-up

**IRIX and SGI.** The CPU PROM sizes memory, numbers the nodes and builds the routing tables, and the base I/O monitor sets up the I/O devices and the inventory (chips `software/firmware/ip27/prom-memory-sizing.md`, `prom-node-numbering.md`, `prom-routing-tables.md`, read in the shipped image). IRIX reads the result; the configuration graph is read "by every guest" for processors, memory and the console (`firmware-handoff-structures.md`).

**What we do.** After the hand-over the layer still maps the Bridge, re-sets the IOC3's base register and UART, probes the eight PCI slots, sizes RAM by guarded reads and takes the smaller of that and the PROM's configuration, numbers the other nodes' Hubs and writes the routing tables, starts the SCSI controllers with no microcode download, and builds its own tree (`devarc/src/ip27.rs:920` to `1000`; `devarc/README.md`; `docs/status/gaps/firmware.md` FW-IP27-13 and FW-IP35-09). The Octane and Indy layers already skip what their PROMs did (`devarc/README.md`, `ip30chain` and `ip22chain`); the Origin ones do not.

**Why.** The layer was built to run after a reset that wiped everything, so it assumes nothing. On the chain route that is required. On the little-endian PROM route the memory size, node numbers and routing are already done, so repeating them is choice. The disk and console drivers are required for now: the PROM's SCSI code lives in the base I/O monitor (item 1), which does not run.

**Fix.** In order: take the RAM size from the PROM's configuration only (S); skip node numbering and routing when the PROM did it (S, but unverified that the PROM's tables suit NT's use); read the node, slice and processor list from the PROM's inventory so the HAL can launch (item 3) (M); then, once item 1 is done, call the PROM's console and disk routines through the device-services table as the O2's layer does (`crates/arcfw/src/promsvc.rs`, `docs/designs/authentic-firmware.md` section 3.2). Proof: the Origin LE-PROM desktop checks with the layer's console showing no probe lines.

### 7. The chain loader rewrites SGI's sector 0

**IRIX and SGI.** SGI's tools reflash a node with a whole image through the PROM's own flasher; the PROM's reset table at `0x0` to `0x3f` is re-entered by a second processor at `0xbfc00010` and by the launch call at `0xbfc00038` (`docs/designs/chain-load.md` section 3.2, from the shipped payload). Reflashing is a supported SGI operation (`docs/designs/authentic-firmware.md` section 3.3).

**What we do.** The Origin 200 and 2000 shim replaces the two words at `0x0` and adds a 296-byte stub at `0xdde00` in the free tail; the Origin 300 family stub overwrites 26 default vector-table slots (`0x110` to `0x1df`) in sector 0 and keeps a record and layer in the flash tail (`crates/nodeflash/src/bootblock.rs:192`, `chain-load.md` sections 3.2, 3.3, 3.5 and 9). It clears the mode word's byte-order bit, the PROM's parameter-block signature, and resets the Hub; on the Origin 200 the layer crosses the reset in RAM. Its effect on IRIX is rated unknown (`chain-load.md` section 7, items 7 and 12).

**Why.** A start-up block that runs in either byte order is required to dual-boot from one flash, because the R10000 cannot branch on its own order without running some instruction first (chips `platforms/ip35/dual-boot.md`). Which slots hold the stub is choice, forced only by the stock payload leaving 8,752 free bytes on the Origin 200. The RAM route is required only there, and unknown on hardware.

**Fix.** The full-image path already built and host-tested (`reflash`, `flashcommit`, `tools/pack/startblock.py`, FW-X02 and FW-X03): our start-up block and both PROM halves replace the payload, and the shim only installs. It needs the dual image of item 8 and the little-endian monitor of item 1 on the Origin 200 and 2000. Proof: the host power-cut sweeps, `origin200-reflash`, `origin300-switch`, and the unrun check that IRIX boots under the installed image. Whether SGI's own flasher accepts our image is unknown.

### 8. The Origin 200 and 2000 PROM is stored compressed with our unpacker

**What we do and why.** The 1 MiB node flash has 8,752 free bytes after SGI's payload, so two PROM builds fit only compressed, and the packed image expands itself with our own decoder at reset (`tools/pack/ip27pack.py`, `ip27/prom/unpack`, `docs/designs/ip27-compressed-prom.md`). Required by the part's size. The IP35 family has 620,888 free bytes and does not need it. No fix; recorded so nobody tries to remove it.

### 9. NT's boot variables are kept beside SGI's

**IRIX and SGI.** The PROM keeps its variables in fixed-width fields in the node NVRAM (Origin 200), in two flash sectors (Origin 300 family), in the Indy's battery RAM, the Indigo2's EEPROM and the O2's flash segment (chips `software/firmware/<family>/prom-environment.md`). On the Indy and Indigo2 the settings table is 256 bytes with a checksum, written data first and checksum last: SystemPartition 48 bytes, OSLoader 18, OSLoadFilename 28, OSLoadOptions 12, OSLoadPartition 48, AutoLoad one byte (`Y` or `N`) (chips `software/firmware/ip22/prom-environment.md`, established). SGI's PROM autoboots the program that SystemPartition and OSLoader name, normally sash, and IRIX's `setenv` writes the same table.

**What we do (Indy and Indigo2, changed 2026-12-21).** Two of NT's variables live in SGI's own table: `os_type` is OSLoader (`nt` means NT, anything else means IRIX, and NT's write of `irix` stores `sash`), and `AutoLoad` is SGI's flag (NT's `Yes` and `No` are `Y` and `N`). The HAL writes them there data first and checksum last, and reads them back (`ip22/hal/src/ostype.rs`, `nvram.rs`); the layer takes AutoLoad from the table at every start (`devarc/src/ip22.rs`), so both survive a power cycle and IRIX's `printenv` sees them. These do not fit, and stay in the NT block, a permanent RAM page that survives NT's restart and is lost at power-off (`crates/arcfw/src/env.rs`; `derive_boot` rebuilds the paths from the disk at every start): `OSLOADER`, because NT's path is longer than the 18-byte field; `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS` and `SYSTEMPARTITION`, which fit by size but are the fields SGI's PROM and IRIX boot IRIX from, so writing NT's values there would send IRIX's autoboot to NT's paths; and `COUNTDOWN`, `LOADIDENTIFIER`, `LASTKNOWNGOOD` and `FWSEARCHPATH`, for which SGI's table has no field. The Origin 200 writes the fields SGI defines in place (`ip27/hal/src/bootvars.rs`). The Origin 300 family keeps the rows SGI defines that IRIX does not boot from in the base I/O NVRAM since 2026-12-22, under the table's checksum (`crates/arcfw/src/env.rs` `NvAndPage`, `ip35/hal/src/bootvars.rs`), as the Indy and Indigo2 do for `AutoLoad`: `TimeZone`, `AutoLoad` and the rest, so a power cycle keeps them. Since 2026-12-28 booting NT writes none of them by itself: the `AutoLoad=Yes` the stage needs to start NT stays in RAM. The boot paths the stage derives are still written into SGI's fields on the Origin 200 family and the O2, which share them with NT. Until then the stage's own notes said the layout was unread, which stopped being true when chips `software/firmware/ip35/prom-environment.md` read the whole table. A value too long for its row is refused with `ENOMEM`, and a table the PROM has not made valid is left alone. The five boot rows (`OSLoader`, `SystemPartition`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions`) and the names with no row (`COUNTDOWN`, `LASTKNOWNGOOD`, `LOADIDENTIFIER`, `FWSEARCHPATH`, `OSMODE`) stay in the page; `COUNTDOWN` and `FWSEARCHPATH` are also kept in NT's flash log (`crates/arcfw/src/flashlog.rs`). The first draft wrote the five boot rows too: `origin300-return` then ended its return to SGI's PROM at `Boot file not found ... osloader.exe` and `Unable to boot; press any key`, because the PROM's autoboot followed NT's paths instead of reaching its menu. `origin300-store` proves the power cycle.

**Proof, 2026-12-22.** `origin300-store` failed on trunk ("not readable, status c0000001") and passed with the change (valid checksum, `os_type` nt, `TimeZone` `EST5EDT` read back through the HAL after a restart and a power cycle with empty RAM); `origin300-return` passed. Evidence `shoji-ip35-env-store`. The other four machines of the family were not power-cycled ([notebook](../notebooks/ip35.md)).

**Why.** The widths and the shared names are required. Losing the unfitting ones at power-off is our choice: nothing in SGI's table can hold them, and the path ones are derived from the disk again at the next start.

**Proof, 2026-12-21.** `indy-var` and `indigo2-var` (the first run, failed on a wrong HAL name in the check file, not on the guest) set one variable of each kind, restart, then power-cycle (a new iris on the table the first left, RAM empty): the layer halts on AutoLoad both times, and `bootcheck ip22-table` finds the table equal to its seed except byte 178 (Y to N) and a valid checksum, so IRIX's fields are unchanged. Both ran on an iris with the byte-order batch fix of `docs/status/iris-dependencies.md` finding 1 (a private build, not pushed). Host tests: `ip22/hal` (`ostype`, `nvram`), `ip22/prom` `test_ostype`.

### 10. The Indy and Indigo2 one-image flash patches SGI's image

**IRIX and SGI.** SGI's PROM autoboots the program its environment names (SystemPartition, OSLoader, OSLoadFilename, AutoLoad), normally sash from the volume header. IRIX needs no patch to start.

**What we do (changed 2026-12-21).** The auto-boot is left as SGI wrote it: the packer no longer redirects the call into a hook, and the hook crate is gone. NT starts the way sash does: with `os_type` nt the environment's OSLoader is `nt`, a small program in the volume header of the boot disk (`chainload/ip22/src/nt.rs`, built by `chainload/ip22/build.sh`). It calls SGI's own flip routine in the flash (it XORs the CPU-board EEROM's word 0 and stores WR_ST, the route `docs/designs/chain-load.md` section 6 and `docs/designs/indy-firmware-handoff.md` describe; the Indy's is at `0xbfc0a810`, the Indigo2's at `0xbfc01f00`, both in flash code the packer does not move) and restarts the CPU little-endian. If the routine returns, it stores the restart through the MC's big-endian view as the chain loader does. The little-endian half does the reverse: it flips back to big-endian when OSLoader is not `nt`, and SGI's PROM then autoboots sash as it always has. What `tools/pack/ip22dual.py` still rewrites is item 11 below: the reset vector and the four exception vectors (`VECTORS`, `dispatcher`), and SGI's RAM-running code with its jumps, constants and 1,046 table words (`ip22reloc.py`).

**Why the rest stays.** Required until a little-endian rebuild exists: the 512 KiB part cannot hold SGI's image and ours as SGI stores them, and the reset-time branch on byte order is the only way both can start (`docs/designs/dual-boot-image.md`, chips `platforms/ip22/dual-boot.md`). The relocation stays until the flash is bigger or the big-endian half is our rebuild. The cost is that `nt` must be in the volume header of the disk SystemPartition names; without it SGI's PROM reports the missing file, as it would for a missing sash.

**Proof, 2026-12-21.** `indy-os-type` and `indigo2-os-type` start big-endian with OSLoader `nt` and reach the NT desktop through SGI's unpatched auto-boot, on an iris with the batch fix (on the bench's `2311cb13d` the same runs stop after the switch text: finding 1). On 2026-12-27 both, `indy-return` and `indigo2-return` passed on an iris that also gives the low memory alias back (finding 6). That defect, not the firmware, was why the way back to IRIX failed. The packer's test shows the relocated image has SGI's bytes at the auto-boot call.

### 11. The Indy and Indigo2 little-endian half does not run SGI's PROM

**What we do.** The little-endian half is our own reset path: it sets the memory controller's little-endian bit, brings the memory controller up from reset, moves the RAM banks to physical 0, sets up Newport video, reads the settings from battery RAM, and enters the layer, which drives the SCSI controller itself (`ip22/prom/src/le.rs`, `mcinit.rs`, `newport.rs`, `handover.rs`; `ip22/prom/README.md`, "The little-endian build"). None of SGI's 1,277 functions runs on this route.

**Why.** Required today: SGI's functions are big-endian and 490 of them touch memory in ways a little-endian processor reads differently (the census in `ip22/prom/README.md`). Moving the banks to physical 0 is required by NT's MIPS exception vectors, which live there; the memory controller's behaviour for it is inferred. Chips records the memory bring-up order the code follows (`software/firmware/ip22/prom-memory-bringup.md`).

**The one-image flash still rewrites SGI's reset and exception vectors, for this reason.** A big-endian and a little-endian CPU fetch the same flash bits from `0xbfc00000` and read them as different instructions, and the PROM's vector words are big-endian code. So the packer rewrites the five vectors (`0x000`, `0x200`, `0x280`, `0x300`, `0x380`) as a nine-word dispatcher that begins `mfc0 k0, Config; andi k0, k0, 0x8000`: Config.BE set takes SGI's original jump, clear takes the little-endian PROM's vector (`tools/pack/ip22dual.py` `dispatcher`; `docs/designs/dual-boot-image.md` section 2.8). The big-endian path clobbers `k0` before SGI's code runs, a departure from stock. It, and the move of SGI's RAM-running code into a compressed stream that the 512 KiB part needs, go when the little-endian rebuild exists or the flash is bigger.

**Fix.** The full little-endian rebuild, then the layer calls the PROM through the services table as the O2's does (FW-IND-01, FW-IND-02). XL.

### 12. The Octane's reset path is ours

**What we do.** The little-endian Octane PROM holds only a reset path and the hand-over: it adds `0x1f0` to each HEART bank base so RAM answers at physical 0, brings up the Bridge and console, copies the layer from a flash slot and enters it (`ip30/prom/README.md`, "The little-endian build"). What the stock PROM writes to HEART's memory registers is not in any held source (FW-OCT-04).

**Why.** Required today for the same reason as item 11. The bank wrap is an emulator-only approximation, declared (`docs/designs/octane-nt-platform.md`). **Fix:** the rebuild (FW-OCT-01, FW-OCT-02), XL. The Octane is outside the first preview.

### 13. The O2 stand-alone stage still runs on some checks

**IRIX and SGI.** The PROM sets up CRIME's banks, MACE, the AIC-7880 controllers and the display; the layer inside the PROM takes console, disks, environment, display and cache routines from the PROM through a services table (`docs/designs/authentic-firmware.md` section 3.2, `ip32/prom/firmware/src/arcfw.rs`). That route is faithful.

**What we did.** `o2-desktop`, `o2-poweroff`, `o2-setup` and `o2-iso-setup` booted through `devarc`'s O2 front-end, which programs CRIME, MACE, the AIC-7880 and the display itself (`devarc/src/o2.rs`). The design calls it a bring-up tool, never a route.

**Fixed 2026-12-21, except one check.** Every O2 check but `o2-blank-iso-setup` starts from the PROM image (`tools/bootcheck/boot`, `case $check in o2-*) stage=prom`). `o2-setup` and `o2-iso-setup` run Setup on the PROM route and `o2-prom-setup` is retired into `o2-setup`; the ISO check puts the rebuilt PROM image on the CD as the O2's boot file. The ISO and Setup checks used to idle 560 s of wall time before they looked for the Begin Logon box; under shift 4 the Logon screen saver had blanked it by then on a fast host, so the steps now follow install-done. `o2-blank-iso-setup` cannot move yet: it runs ARCINST from the CD on an empty disk, and on the PROM route ARCINST's "Create System Partition" ended with "Could not create partition (ARC status = 21)", because the layer reads disks through the PROM's SCSI service and has no write path there (the stage's controller has one, added with that check). It stays on the stage until the layer writes through the PROM's own disk service. `devarc/build.sh o2` is a bring-up and diagnostics build, labelled so in `devarc/README.md`, and that check is the only one that builds it. `o2-setup`, `o2-iso-setup`, `o2-desktop`, `o2-prom-desktop`, `o2-poweroff` and `o2-prom-irix` passed from the PROM on 2026-12-21 (jobs in [the O2 status page](ip32-o2.md)).

### 14. The O2's boot variables are seeded into the image

**What we did.** The PROM's flash writer was thought to hang on a loaded host and to report "NO VALID FLASH SEGMENT" under `-icount`, so NT's boot variables were written into the image and the layer never saved anything on its first start (`docs/designs/authentic-firmware.md` section 3.2, "As built").

**Cause, from code and traces.** Two things, neither a hang.

1. The layer's own saves. `derive_boot` saves six variables back to back through the PROM's `setenv`. The PROM's writer does not wait for the program cycle of the last page it writes (its finish step is empty, and the stock PROM's is too), and the AT29C040A stays busy for 10 ms from the last byte. The second save read the segment header during that cycle and printed "NO VALID FLASH SEGMENT" and "Error updating environment variables in FLASH", and the variable stayed in RAM. The stock PROM prints the same two lines when a second environment rewrite starts inside the first one's cycle (`docs/notebooks/prom.md`, the resetenv timeline), and the model follows the data sheet, so the bug was ours. Fixed in `arcfw::env::Paced`, which waits 11 ms after each save; a host test fails without it, and a run with the saves unpaced printed both lines on its first start.
2. The writer's page spacing against the model's load window. The PROM sends a page, spins 0x800 times of register-only work, reads the page's last byte back and goes on if it matches. When that byte is unchanged (the zero fill after the variables) the read matches inside the part's 150 us load window and the next page's first byte follows 99.7 us after the last one (QEMU trace: byte 0x41ff at 14334996336 ns, byte 0x4200 at 14335096040 ns). The model treats a byte for another sector inside the window as a cross-sector load, drops the earlier page and returns a bus error; its source marks that case unimplemented. Written through the PROM with nothing seeded, the segment kept its first page and lost the other three: body sum 0x656791d8 instead of zero and `SYSTEMPARTITION` cut at the page boundary, so the HAL, which reads the segment from the flash, saw no environment and Setup stopped on "No valid system partitions". The PROM is SGI's code and the model follows the data sheet where it has one, so neither changed. What the real part does with that byte is **unknown**: nothing held says, the loop runs about 60 us on a 200 MHz R5000 by my estimate (not measured), and IRIX's flash writer waits 7000 us after each sector before it polls (chips `devices/at29c040a`, a software expectation). The model's missing case is a finding for its owner.

**Fixed.** The seeding is gone (2026-12-21): the image holds only the settings a user makes at the PROM's menu (console, AutoLoad, monitor, `os_type` on the ship variant). QEMU's flash model (`632d1149b12c`, in 11.1.90-19 and later) now ends a byte load on the guest's own accesses and raises no bus error for a late byte, so the checks run without `-icount`; what the real part does with a read inside the load window is still **unknown**. `o2-r10000-prom-desktop` read 100 MHz for 97.5 without `-icount` until the PROM zeroed the CRIME timer before Count (2026-12-22). `o2-prom-irix` sets IRIX's variables at the monitor, two seconds apart as a person types; it passed without `-icount` on 2026-12-22. NT's variables are proved by `o2-setup`: after each of Setup's two restarts the layer prints "boot variables read from the PROM's environment" before it starts the installed `osloader`, which it can only do from the segment the PROM wrote. The HAL still has its own flash writer for the variables NT writes after boot and it is not a PROM call (the audit does not list it as a departure, and IRIX's kernel also writes the flash itself). It follows the PROM's sequence: with write enable on, each sector's 256 bytes back to back, a short spin, then a poll of the last byte until it reads back as written, bounded, with a read-back of the whole sector at the end. It stores only the sectors that differ from the flash, and a variable set to the value it already has stores nothing.

### 15. HAL restart, halt and power-off: now IRIX's paths, with what stays unknown

Rewritten 2026-12-21 against chips `0f1117da` (`platforms/<ip>/restart-halt-and-power-off.md` for ip22, ip27, ip30, ip32 and ip35, and `software/firmware/ip22/prom-software.md`), which reads IRIX's restart, halt and power-off for all five boards. Ratings are chips's: established, inferred, unknown. The HALs now follow it. NT's `HalReturnToFirmware` routines map as Reboot (3, what Start > Shut Down > Restart passes) to IRIX's restart, Halt (0), Restart (2) and Interactive (4) to IRIX's halt, and PowerDown (1) to power-off.

#### Origin 200 and 2000 (IP27)

| Operation | What IRIX does | What our HAL does now | Still unknown or different |
|---|---|---|---|
| Restart, reboot | Stores `0x0ead0040` (restart) or `0x0ead0030` (halt) with `0x100` ORed in to every node's `PI_ERR_STACK_ADDR_A`, waits 1 s, stores `0x81` to `NI_PORT_RESET`; no ARCS call. Established | The same, to every node that has a processor in the stage's restart blocks (`ip27/hal/src/reset.rs`, `crates/hub`). `0x100` is always set | The base I/O PROM turns `0x0ead0030` into its menu and `0x0ead0040` into an autoboot (established). The chain-loader route has no PROM after the reset, so the word is unread there |
| Halt | The restart path with `0x0ead0030` | The same, so the PROM's menu is NT's halt | Which stage of the PROM stops at the menu on the Origin 300 family is unknown |
| Power-off | `sysctlr_power_off` per module: `dsp PowerOff`, a console text, `pwr d 1`, each one ELSC packet over the Hub I2C master to slave 8, then spin. Established; the I2C bit meanings are inferred | The two packets from the first node (`crates/hub/src/elsc.rs`), then spin. The text "Removing power." is not sent | One module only. The packet bytes follow chips's inferred I2C master reading, and no model checks them |

#### Origin 300 family (IP35)

| Operation | What IRIX does | What our HAL does now | Still unknown or different |
|---|---|---|---|
| Restart, halt | The restart word at local-block `+0x8010` of each node, 1 s, then `1` to `NI_RESET_ENABLE` and `6` to `NI_PORT_RESET`. Established | The same on the boot node only (`ip35/hal/src/reset.rs`, `crates/bedrock`) | The HAL knows only its own node. The return-to-IRIX path still resets with 4 |
| Power-off | `* pwr d` as an L1 text command. The string and call are established, the L1 reading it as power-down is inferred | The same through `bedrock::l1::power_off`, then spin | Request `0x2005` is not used: its meaning is unknown |

#### Octane and Octane2 (IP30)

| Operation | What IRIX does | What our HAL does now | Still unknown or different |
|---|---|---|---|
| Restart | Calls the ARCS Reboot vector (offset `0x30`, slot 6). No register write. Established | Calls the little-endian layer's Reboot entry when the SPB at `0x80001000` carries our signature, and sets HEART's reset bit itself otherwise (`ip30/hal/src/reset.rs`). The entry is code that keeps no state and sets the bit (`devarc/src/ip30.rs`) | What the stock PROM's Reboot does after its stub is unread. The layer's entry stands in for it. The layer's other entries use state in memory the kernel reclaims: a first version of this change called one and bug-checked Setup (observed, `octane-vga-setup`), so only these two entries are replaced |
| Halt | Calls ARCS Restart (offset `0x28`) on every processor; the PROM shows "Okay to power off the system now" and restarts | Whichever processor takes the call enters the layer's Restart, which resets the whole machine | The other processors are not called one by one. The layer shows no dialog on the Octane |
| Power-off | `cpu_soft_powerdown`: register `0x0A` to `0x30`, register `0x4B` to (old AND `0x2a`) OR `0x81`, then repeat `0x4A` to `0x08`, a read of `0x0E` and a 10 s wait. Established | The same (`crates/ds1687`) | None found |

#### Indy and Indigo2 (IP22)

| Operation | What IRIX does | What our HAL does now | Still unknown or different |
|---|---|---|---|
| Restart | ARCS Reboot (`0xa0001020` vector, slot `+0x18`); the PROM routine at `0xbfc006cc`. Established | Calls the little-endian layer's Reboot entry when the SPB is ours, else sets `WR_ST`. The entry sets `WR_ST` and keeps no state (`devarc/src/ip22.rs`) | SGI's big-endian entry is never called from the little-endian CPU, so the stock PROM's routine does not run. A first version called the layer's stateful entry and bug-checked Setup at its restart (observed, `indy-setup`, `indigo2-setup`) |
| Halt | ARCS Restart (`+0x14`); the PROM shows "Okay to power off the system now. Press any key to restart." and restarts. That it waits for a key is inferred | Calls the layer's Restart, which prints the same line and waits for a key (`crates/arcfw/src/stage.rs`). Without our SPB it prints the old text and powers off | The wait is inferred. The layer's line breaks are ours |
| Power-off | `cpu_powerdown` in the kernel: mask the DS1286 watchdog alarm, zero the watchdog, then repeat the panel store and clear a time-of-day alarm. No PROM call. On an Indy with `prompoweroff` set, ARCS PowerDown first. Established | The clock steps from `crates/ds1386` and the panel store, repeated. The text still goes out first | `prompoweroff` is not read, so ARCS PowerDown is never called. The panel store writes `0`, IRIX writes `0xfffffffe` |
| Interactive | Unread | Sets `SIN` and returns to the stock PROM as before | Unknown |

#### O2 (IP32)

| Operation | What IRIX does | What our HAL does now | Still unknown or different |
|---|---|---|---|
| Restart, halt, reboot | Writes the flash environment, clears the CRIME ECC enable (`0x14000200`), stops GBE, then jumps to the PROM's re-entry `0xbfc00100` (`0xbfc00000` below flash major version 2) with a0 = 5 (restart, halt) or 6 (reboot). No CRIME reset. Established | Unchanged: a flush and the CRIME cold-reset store (`ip32/hal/src/reset.rs`) | A HAL that stopped GBE and ECC and jumped to `0xbfc00100` with a0 = 5 or 6 and a2 and t9 set to it did not come back on the rebuilt PROM: `o2-setup`'s first restart never started the second boot (observed, one run). Whether the rebuilt PROM keeps that entry, and the processor state it needs, is unknown. Chips has not settled a2 against t9 either. `o2-blank-iso-setup`'s stand-alone stage has no PROM to enter. Separately, IRIX's own reboot (not NT's) now works on the model: with QEMU `sgi-origami` commit `4a56c918bdb` (merged), IRIX 6.5.30 reboots on both our dual-order PROM and SGI's stock 4.18 PROM and each reaches a second login (before it, a software restart left the PROM's private window unarmed and IRIX stopped after "INIT: New run level: 6", evidence `o2-reboot-review`). That shows, on the model, that both PROMs take IRIX's re-entry at `0xbfc00100` and come back. It does not show what NT's HAL would need there, so the HAL keeps the CRIME reset |
| Power-off | IRIX's `cpu_powerdown` DS1685 sequence | Unchanged | None |

#### What is not covered

- Power events that start from the machine: the O2's front switch, the Indy-class switch interrupt, and the Origin controller's power-down messages. The HAL handles none.
- Anything on real hardware.

#### Runs

Bench QEMU `e37f28b74fa3` and the bench's iris, one run each on the final tree (shoji `main` plus this change), none repeated for a pass. Slurm job ids in brackets.

- **Passed:** `indy-poweroff`, `indy-restart`, `indy-le-prom-desktop`, `indigo2-poweroff`, `indigo2-restart`, `octane-restart`, `octane-prom-desktop`, `o2-poweroff`, `o2-prom-desktop`, `origin200-le-prom-desktop`, `origin200-os-type`, `origin300-le-prom-desktop`, `origin300-os-type`, `origin300-return`, `origin350-return`, `fuel-return`, `onyx350-return`, `tezro-return`. `origin200-os-type` and `origin300-os-type` are the Origin restart checks: NT restarts through `HalReturnToFirmware` and the second logon reads what the first set. No separate restart check was added. The O2's HAL is unchanged by this work.
- **Did not run:** `indy-return` and `indigo2-return` need `IRIX_DISKS` with `indy-uber-f83b5c1e.chd`, which the bench's `ip22.env` does not set (they stopped there on an earlier tree). `origin2000-return`, `origin2000-mp2-return` and `onyx2-return` are refused by `boot` (no little-endian start for the IP27 dual-order flash image, FW-X03 on an earlier tree). `indigo2-express-poweroff` is refused (the little-endian PROM stages no Express files on an earlier tree).
- **Not exercised:** no check runs the power-off paths of the Origin boards or the Octane. The IP27 and IP35 power-off sequences, the Octane's DS1687 sequence and the front-panel loop's alarm handling are covered by host tests only, and no emulator model is known to answer the module controller or the L1 for them. `indy-poweroff` and `indigo2-poweroff` end at the panel store, which iris notes as a power-off.
- **Defects the first runs found, fixed or dropped.** On the first tree, calling the layer's own Restart or Reboot entry from the kernel bug-checked Setup (`octane-vga-setup`, `indy-setup`, `indigo2-setup`): the entries read state in memory the kernel has reclaimed. The IP22 and IP30 entries now keep no state. A jump to the O2's `0xbfc00100` hung `o2-setup`'s first restart, so that change was dropped. `origin300-return` also failed once on the Next Tip crop hash and passed on the final tree.

## What I did not check

- What NT's HAL needs at the O2 PROM's re-entry at `0xbfc00100` (item 15): the one jump tried did not come back. IRIX's own reboot through that entry works on our PROM on the model since QEMU `sgi-origami` commit `4a56c918bdb`, so the entry exists; the difference between IRIX's jump and the HAL's was not examined.
- The IP35 family's full low-memory map (item 4): settled on 2026-12-21 from chips `platforms/ip35/address-map.md`, which has it up to first free memory at `0x40000`.
- Whether NT's start stub can run on a processor the PROM launches (item 3): settled on 2026-12-21 by the runs in item 3.
- The Indigo (IP20), the IP28 and the Visual Workstation, which have no firmware path of ours.
- Anything on real hardware. Nothing has run there, and every "observed" in the linked designs is a result of a model.
