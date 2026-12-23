# IP27 CPU PROM 6.156: node numbering and boot-processor election on a two-node Origin 200

Status: written 2026-11-24 from captures of that week. Main's IP27 PROM has since been rebuilt past the banner; this page
has not been re-checked against that code.

Question: when the IP27 PROM is rebuilt past the banner, must the rebuilt image number the nodes and elect the boot
processor differently from SGI's 6.156, so that the little-endian NT HAL can run on it? Answer from the evidence below: no
difference is needed or justified today, so no divergence module and no `divergences.d/numbering.txt` exist. The check that a
faithful rebuild repeats stock exactly could not be made, for two reasons given under "What blocks the comparison".

Grades: **observed** = seen in a stock capture on QEMU's `origin200` with `topology=origin200-dual` (model behaviour, not
hardware); **chips** = stated by the chips pages (the chips reverse-engineering repository, separate from this tree) `platforms/ip27/prom-node-numbering.md` and `prom-multiprocessor-start.md`
(read from the shipped image by their authors; I did not re-read the instructions); **inferred**; **unknown**. Addresses are
the PROM's mapped addresses (`0xc00000001fc00000` + flash offset), shown as the low 32 bits.

## Method

Machine: `origin200` with `topology=origin200-dual` (two IP29 boards joined by a direct link, two processors each, four vCPUs),
the sgi-origami QEMU at `d48d8dabc8b`, SGI's unmodified 6.156 payload as flash, `--rtc vm,base=2026-01-01T00:00:00`,
`--emu-id 42`. The dev plugin of Launcher's `--pc-trace` (the unmerged an earlier change and 4622) refuses a machine with
more than one vCPU. I removed the refusal and made its callbacks return unless the vCPU index is 0, so a trace holds
node 0 slice A only (a node has two processors, slice A and slice B): every `io`, `cp0`, `cache`, `sync` and first-run `tb` record belongs to that processor, and `ic` is its
instruction count. The patch (the refusal deleted, a vCPU-index check at the top of the memory, instruction, block and stop callbacks of
`tools/plugins/pc-trace.c`) is not committed anywhere: the plugin belongs to the unmerged pull requests.

```sh
python3 -I tools/compare/scenario.py --run-tool RUN_TOOL --qemu QEMU --machine origin200-dual --icount off \
    --firmware UNPACK/segments/ip27prom.bin --out OUT --limit 30000000 --tb \
    --stop-text 'Testing/Initializing all memory'          # pass 1, to the end of the numbering
python3 -I tools/compare/scenario.py ... --limit 60000000 --stop-text 'NVRAM checksum is'   # pass 2
```

The `--machine origin200-dual` and `--icount` options are in the tool change on the branch `ip27prom-s3-numbering`
(commit `1d2a838b`); main's `tools/compare/scenario.py` does not have them. The traces are 0.9 GB (6.05 million
records, 252 million instructions) and 3.5 GB (21.4 million records, 1,062 million instructions) and were deleted after
analysis; one capture each was analysed in detail.

## What the stock run does (observed, node 0 slice A)

The machine boots twice. After the first pass the monitor reports "Some module(s) did not have module id(s)", assigns ids and
resets the machine; the console then names the global master `/hw/module/0/slot/MotherBoard`
in pass 1 and `/hw/module/1/slot/MotherBoard` in pass 2. The name changes with the module id; the processor does not (below).

| Step | PC | Request by node 0 slice A | Seen in |
|---|---|---|---|
| reset marker | `bfc00ec0`, `bfc00ee0` | `PI+0x420` := 0x52737430, then `NI_PORT_RESET` := 0x81 (the restart; the reset block runs twice) | both passes |
| cached-alias size | `1fc01140` | `PI_CALIAS_SIZE` := 1, once per reset | both passes |
| election | `1fc4f4bc`, `1fc4f598`, `1fc4f5a8` | reads the machine-type word at flash 0x90 (1), reads the flag word at I/O interface +0x150 (0x300c00000), writes it back with bit 35 set (0xb00c00000): this slice is the global master | the write in both passes, the reads in pass 1 |
| mailbox cleared | `1fc519d0` | own `NI_SCRATCH_REG1` bits 15:0 := 0xffff ("no number yet") | both passes |
| peers flagged | `1fc51e68` | own mailbox bit 51 set | both passes |
| own number | `1fc4d718` | own mailbox bits 15:0 := 0 (node 0 keeps number 0) | both passes |
| node 1's number | `1fc14dd8` | one routed write of node 1's mailbox, request word 0x7b0000000109, data 0x2115ec10001 (bits 15:0 = 1; the read before it returned 0x2115ec1ffff) | pass 1 (checked) |
| number change | `1fc4d37c` | three stores of `NI_STATUS_REV_ID` := 0x20020030 (bits 16:8 = 0, so the stores change nothing) | both passes |
| after numbering | `1fc4f6dc`, `1fc5282c` | flag word := 0xb00d00000 (bit 20 added), then mailbox := 0x8019c06c10000 | both passes of the longer capture |

Not seen from this processor in either pass: any write of `PI_REGION_PRESENT` (`PI+0x18`); any write that clears
`NI_STATUS_REV_ID` bit 17 (coarse region mode; the stock run keeps fine mode, as chips predicts below 64 nodes); any
`NI_STATUS_REV_ID` write to node 1 (chips: that register is written remotely only for a Hub with no processor, and node 1
has processors here); any write of `PI_CALIAS_SIZE` other than the 1 at reset (the monitor writes 2 later, at `11c00288`, outside
this stretch (the trace from reset through the numbering, which this page analyses). The routed requests to node 1 are reads of its mailbox and scratch registers, the all-ones writes (32, request
word 0x7b0000000401) and the 0xf writes (request words 0x7b0000038001 to 0x7b0000038179) of the routing set-up, and the one
number write.

Node 0 slice A is the global master in both passes: bit 35 is set at `1fc4f5a8` at instruction 241.8 million in pass 1 and
772.9 million in pass 2. So the module id changes the printed name, not the elected processor.

## What a one-vCPU trace can and cannot show

Visible (observed): everything node 0 slice A sends to its own Hub and to node 1 through the routed-access registers, in
order, with widths and values; the election result as a flag-word write; the console lines it prints.

Not visible:

- **The other three processors.** Node 1's local master is the one that waits on its mailbox ("Local Master: Waiting for my
  NASID", polling bits 15:0 for anything but 0xffff), and then writes its own `NI_STATUS_REV_ID` with the number it was given
  (chips: the store routine at `1fc4d37c`, called from `1fc520dc`). Whether node 1's Hub then reads 1 is therefore known only from the master's request
  and chips, not seen. Slice B of each node (the local slave) is likewise invisible.
- **The election rule.** The trace shows the winner writing bit 35, not why the other candidate does not. chips rates the rule
  itself inferred, not read in full. What node 1's candidate does (it must not set the bit) cannot be seen.
- **Anything that depends on which processor is the master being a different one.** A rebuild that elected node 1's slice A
  would make node 0 slice A run the "Local Master" path, which this capture never executes (**unknown**).

## What blocks the comparison

1. **Deterministic capture is not possible on the dual with this plugin.** Launcher's deterministic setting is `-icount shift=3`
   on `tcg,thread=single`. With four vCPUs and the dev plugin there, three runs ended in SIGSEGV (exit 139) with at most 11
   records flushed; the callbacks received vCPU index 0 for events of slice B (it read `PI_CPU_NUM` = 1) and values such
   as 524288 for later ones, so I take it the plugin's per-vCPU instruction counter was indexed out of range. I did not find
   the cause (plugin or QEMU's plugin core). With `--icount off` (multi-threaded TCG) the plugin works and the index is right.
2. **Without icount two stock runs differ.** Two captures to the same console text have 6,049,887 and 6,046,345 records and
   252.1 and 253.2 million instructions; `promtrace.py diff` reports the first difference at request 15 (the interleaving of the two
   processors' reset code) and the console differs at byte 343 (the discovery time, 23,606 against 60,947 microseconds).
   A rebuilt image cannot be shown identical to stock with these captures.

The faithful-rebuild check for this stretch was not done. When this was written the rebuild covered the stock run from reset
to the banner only (205 of 208 functions). Main has rebuilt further since (see [the PROM notebook](../../notebooks/prom.md)),
and this check has not been run against main.

## Does the NT HAL need a different numbering or election? (inferred: no)

What the repository records about the HAL on a two-node machine (`docs/notebooks/origint.md`): the loader (devarc) elects the
boot processor by the module's first-slot code, has that processor write number 1 into node 1's Hub by routed access, and the
parked processor of node 1 reacts to its number changing. The stock run does the same three things in the same order: node 0
slice A is the master and a routed write puts 1 into node 1's mailbox (both seen), then node 1's own processor changes
its number (chips, not seen). The HAL's
open needs on the second node are node 1's memory placement, byte order, the ARC block and starting the processor through
restart blocks; none of them is a numbering or election property, and the slave loop that would replace the restart blocks
belongs to the stretch after this one.

So no divergence is declared. What would change this: a HAL boot on a PROM-numbered dual that fails because a node reads the
wrong number, or because NT needs a boot processor other than node 0 slice A. Either would go in `numbering.txt` as a named,
switchable difference with its reason and build option, outside the faithful path. Unknown today: node 1's side of the
numbering (needs a trace of its processor), and the second pass's slave behaviour.

## To settle the open items

- Make the dev plugin work under icount with more than one vCPU (or record per vCPU with a stable index), then capture stock
  twice and compare byte for byte, as the single-node capture does.
- Capture node 1 slice A in the same run (a second index filter) to see its mailbox poll and its own number change.
