# Spike: capturing the O2 PROM's device requests, with values

Status: throwaway spike, not reviewed, not for landing. It answers the top risk in
[the PROM pipeline design](../designs/prom-rust-pipeline.md): can our QEMU tree record the
values of the stock O2 PROM's device reads and writes, not only their addresses, and can two
captures be made identical. It also drafts the trace format and a comparer.

Ratings: **observed** means a command in this note produced it. **inferred** follows from
observations or from reading code. **unknown** is open.

## Headline

- **Observed: yes, values are capturable.** QEMU's TCG plugin API on our tree
  (`sgi-origami-11.1.90-2-188-g31bd5b20a13`, `build-fast`) hands a memory callback the physical
  address, whether the access is I/O, its width, direction and value, including for MMIO. No QEMU
  change was needed. 198 553 plugin records matched the `memory_region_ops_read`/`_write` trace
  events one for one (address, width, value, direction, order), including every 8-byte access.
- **Observed: two captures of the stock 4.18 PROM to the serial menu are identical** once the RTC
  base is fixed: 1 390 757 normalised requests, byte-identical raw files (instruction counts
  included) up to the shorter run's stop, same serial transcript, same framebuffer hash. Before
  the fix they differed at the first RTC register read.
- **Observed: the stock launcher cannot do it as shipped.** It needed an extension of
  `tools/plugins/pc-trace.c` and a fixed RTC base. Both were done in a scratch Launcher worktree
  and saved as a patch on the shoji branch; nothing in Launcher was committed.
- **Observed: the chime does not initialise in this model**, so there is no seed to record.
- **Hazard, observed:** an uncapped trace wrote 18 GB in about 8 minutes (the PROM polls timers),
  and `df` reported the scratch filesystem at 100 % (330 MB free) while it ran. A record limit is now in the
  plugin; any future capture needs one.

## 1. How to capture values

Cheapest working route (observed): extend the existing `--pc-trace` plugin rather than add a
launcher. The launcher already loads `pc-trace.so` for `--pc-trace SPEC` on the O2 (it refuses
only with O2 storage disks), so the extension is one new spec line, `dev`, and no launcher change.

What `dev` records, in program order, as JSON lines in `pc-trace.txt.dev.jsonl` beside the
run's other files:

| Record | How | Rating |
|---|---|---|
| MMIO read/write: physical address, width, direction, value, program counter, instruction count | memory callback on every instruction, `qemu_plugin_get_hwaddr` and `qemu_plugin_hwaddr_is_io` to keep only I/O, `qemu_plugin_mem_get_value` for the value | observed |
| `mtc0`, `dmtc0` with register, select and the source GPR's value; `tlbwi`, `tlbwr`, `eret` | decoded from the instruction word at translation; GPR read at execution | observed (2 397 in the run to the menu) |
| `cache` operations: op field and effective address | same | observed (838 419) |
| Instruction count | inline per-vCPU counter | observed |

Details worth knowing:

- **MIPS has no named registers in the plugin API** (observed: `qemu_plugin_get_registers()` is
  empty). The plugin therefore builds GPR handles by number, `(n+1)<<1`, which is the internal
  encoding in `plugins/api.c`. This works and is fragile. The clean fix is a core register XML
  for `target/mips`. Also inferred: the stock `--pc-trace` register columns (`v0,a0` in its spec
  syntax) cannot work on this target, for the same reason.
- GPRs read as 4 bytes in 32-bit mode and 8 in 64-bit mode (`mips_gdb_get_regl`), so a value's
  sign extension depends on the CPU mode (inferred from source).
- **Device name** comes back as `anon<host pointer>` for unnamed regions, which differs per run.
  The plugin now leaves it out for those (observed that it broke the first byte diff).
- **Poll folding in the plugin.** A run of reads of one register with nothing logged between is
  one record with the first value, last value, count and last instruction count. Without it the
  first 56 million instructions were 8.4 million records (1.1 GB); with it the whole run to the
  menu is 2.86 million. `dev raw` turns folding off (used for the cross-check).
- `dev limit N` caps the records (the file ends with `"truncated":true`). `qmp quit` is needed
  to flush: the plugin writes the `end` record at exit.
- **Cost.** A memory callback on every access forces the slow path. To the menu, about 2 minutes
  wall on a heavily loaded host (observed; load average 200 to 600), with `-icount shift=3`.
- **Trace events as cross-check, not source.** `memory_region_ops_read`/`_write` carry the
  physical address and value but no program counter, they log device-master DMA too and flood
  (270 MB for 2.5 million events by the time that run was stopped). Checked on a `dev raw` run (observed): all 198 553
  plugin I/O records equal the first 198 553 events for cpu 0, in order; no access was split.
- `qemu_plugin_mem_get_value` is the guest-visible integer (after byte swap), not bytes, so the
  same convention holds for a little-endian build (inferred).

### Extensions this needs in the launcher repository (nothing committed; patch saved)

1. `tools/plugins/pc-trace.c`: the `dev`, `dev raw` and `dev limit N` spec lines above (about
   250 lines). It writes `OUT.dev.jsonl` because the launcher fixes `out=` at
   `/run-output/pc-trace.txt`; a proper change would add a second output argument.
2. `--rtc-base DATETIME` (or a fixed default whenever `--rtc vm` is used): passes
   `-rtc clock=vm,base=...`. The spike used an environment variable in `machine_shape()` of
   `launch.py`. Without a base the O2's DS1685 clock follows the host time of launch.
3. Seeding NVRAM or flash: no launcher option changes the O2's `env` variables, so the spike
   built a flash image (section 2). A `--set env.NAME=VALUE` or a seeded `--state` directory
   would replace that.
4. A stop point that does not depend on the host: the spike waits for the console text with
   `tools/launcher wait`, then `qmp quit`, and the comparer cuts at the text. A plugin-side
   "stop the VM after this UART text" would make raw files equal-length.
5. Smaller launcher findings: `--assets-root` must contain `assets/`, and `--firmware` is given
   as `assets/firmware/NAME`; `screendump NAME` takes a plain filename and writes it into the
   run directory.

The patch is `tools/prom-trace/origami-pc-trace-dev.patch` on shoji branch `spike/prom-trace`.

## 2. The capture

Machine and inputs (observed from `run.json`):

- QEMU `31bd5b20a136c5c7ae13ee85a7e6ce6ef7eafd7d` (`sgi-origami-11.1.90-2-188-g31bd5b20a13`),
  `build-fast`, built here with `tools/launcher build qemu --src <worktree>` (29 min 34 s on the
  loaded host, from scratch).
- Machine `o2`, R10000, 1024 MiB, `-accel tcg,thread=single -icount shift=3,align=off,sleep=off
  -rtc clock=vm,base=2026-01-01T00:00:00`, `--emu-id 42`, `password-clear-input=0` and the three
  `rom-at29c040a-*` settings the launcher requires.
- Firmware: IRIX 6.5.30 media image `firmware/6.5.30/ip32prom.image`, 4.18,
  sha256 `11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c`. The O2 machine
  takes a header-less 512 KiB image: `ip32prom.o2-seed.bin`, sha256
  `8c1898c1a2288f513b620bd4160831b7b1c7c5318b4ffd76be4c51aa5de61165`, whose bytes equal the
  image's after its 0x100-byte header (observed with `cmp`).
- Seed variant `o2-console-d-noautoload.bin`, sha256
  `b3072966726c4f0d40e532fa22fe49232b6d5b4b704d8068b25e818fc333bde6`: the seed with
  `console=d` and `AutoLoad=No` in the `env` segment.

**The env segment trap (observed).** My first variant followed the earlier assets spike's
description (variables at `+0x40`, one balance word making the whole segment sum to zero). It
booted the graphical console with `AutoLoad=Yes` and nothing on serial: the PROM rejected the
segment and rewrote its defaults on first boot. It wrote `AutoLoad=Yes console=g
diskless=0 dbaud=9600 volume=80 sgilogo=y monitor=h TimeZone=PST8PDT netaddr=192.0.2.1
crt_option=1`, with segment length `0x3f0`, byte `+0x11` = 4, version `v1.0`, and two checksums:
the header words sum to zero (balance word at `+0x3c`) and body words `+0x40` to `0x3ef` sum to
zero (balance word is the last body word, at `+0x3ec`). `mkenv.py` takes the header from a flash
the PROM itself wrote, substitutes the variables and recomputes both. Check: with no overrides it
reproduces the PROM's own flash byte for byte. The PROM's first-boot rewrite touched only
`0x400e` to `0x43ff` of the image (observed).

Commands (from an Launcher checkout; `S` is a scratch directory made with
`tools/launcher scratch new o2-ref-capture`, holding `assets/firmware/o2-console-d-noautoload.bin`;
`TOOLS` the Launcher worktree carrying the patch; `SPEC` a file containing the line
`dev limit 20000000`):

```sh
tools/launcher build qemu --src QEMU_WORKTREE
export LAUNCHER_RTC_BASE=2026-01-01T00:00:00      # the spike's stand-in for --rtc-base
RUN=$(tools/launcher run prom --machine o2 --src QEMU_WORKTREE --no-build \
  --assets-root $S --firmware assets/firmware/o2-console-d-noautoload.bin \
  --set password-clear-input=0 --set rom-at29c040a-protection=disabled \
  --set rom-at29c040a-lower-lock=unlocked --set rom-at29c040a-upper-lock=unlocked \
  --emu-id 42 --pc-trace $SPEC --background | grep '^prom-')
tools/launcher wait $RUN mace-a --pattern 'Option?' --timeout 3000
tools/launcher screendump $RUN frame.ppm        # then sha256sum frame.ppm in the run directory
tools/launcher qmp $RUN quit                    # flushes the plugin file
python3 -I tools/prom-trace/promtrace.py diff TRACE_A TRACE_B --until-text 'Option? '
```

Results (runs `prom-20261123T043553-147180` and `prom-20261123T043557-8e728a`, run together):

| Item | Value | Rating |
|---|---|---|
| Serial transcript | 217 bytes, "Running power-on diagnostics...", the System Maintenance Menu (options 1 to 5) and `Option?`; sha256 `7930225096748a396da37f172a32f369566d3f085d6bd8db186825536e879853`, identical in both runs | observed |
| Requests up to the first time the console has sent `Option? ` | 1 390 757 normalised; 838 419 `cache`, 301 792 I/O writes, 248 149 I/O read records (123 365 518 further reads folded into them), 2 397 CP0 | observed |
| Instruction count at that point | 754 429 773 in both runs | observed |
| Whole raw file at quit | 2 859 683 and 3 039 478 records (the stop is a host-time event); identical up to the shorter one | observed |
| Framebuffer | `d7d9a155815701f85eb66036e98cba2f00914de6579ff527185f8fdb6ef2ff2b` (raw PPM, 1280 by 1024), identical | observed |
| What the frame shows | all black: with `console=d` the GBE shows nothing, so this channel proves little for this scenario | observed |
| Raw record size | about 130 bytes; 295 to 400 MB per run (disposable, not kept) | observed |

Excerpt of the normalised stream (first lines, observed):

```
io r 8 0x14000008 0x100
cp0 mtc0 12 0 0x24000000
cp0 mtc0 12 0 0x400004
io w 1 0x1f3a3707 0x0
io w 1 0x1f3a3807 0x0
```

A raw record: `{"n":1,"ic":13,"k":"io","pc":"0xffffffffbfc003c8","pa":"0x14000008","w":8,"d":"r","v":"0x100","dev":"sgi-crime.registers"}`.

What the stream shows about the PROM (observed): 123 million of the 123.5 million polled reads
are one CRIME register at physical `0x14000038`, read in about 112 000 delay loops with a value
that rises by about 3 per read (inferred: a free-running counter, since the loop's pace is the
instruction count). Two other registers are polled with changing values: `0x1f340000` (2 runs)
and `0x1a001062`/`0x1a002062` (one run each, 1 696 reads). Nearly all reads in the PROM go through
one helper at `0x81004d70`, so a program counter says little about which code asked.

## 3. Determinism

Method: the same capture twice, run concurrently, then `promtrace.py diff` and `cmp`.

| Source | Control | Result |
|---|---|---|
| Instruction timing | `-icount shift=3,align=off,sleep=off`, single-threaded TCG | launcher default for `o2` (observed in `run.json`); never varied here |
| Clock source for the RTC | `-rtc clock=vm` | launcher default with counting (observed) |
| **RTC base** | `-rtc clock=vm,base=2026-01-01T00:00:00` | **needed.** Without it two runs differed at request 1 205 535, a read of the DS1685 seconds register (`0x2f` against `0x07`), while the instruction counts still agreed. The run's `nvram0-clock.raw` differed by the 20 s between the two launches (inferred: it stores the launch time). With it: identical (observed) |
| Identity | `--emu-id 42` | fixed. Without any of `--emu-id`, `--serial`, `--hostid` the launcher picks a random id (documented in `run prom --help`); whether it reaches the PROM's requests was not tested (unknown) |
| NVRAM and flash | a fresh copy from the seed variant each launch | identical, because the PROM's first-boot rewrite is itself deterministic (observed) |
| Plugin device names | dropped when anonymous | needed for byte-equal files (observed) |
| Input | none sent | not exercised |
| Host load | runs overlapped, load average 200 to 600 | no effect seen (observed) |

Result: two identical captures, raw file included, so instruction counts, pointers and poll
counts do not vary either, up to the point where the stop time differs. Not tried: a seeded
`--state` directory, a second QEMU build, iris, keyboard input at a sync point, a graphical
console run. Whether two different builds of one emulator source give the same counts is
unknown; the design already forbids comparing across builds.

## 4. Trace format draft and comparer

On shoji branch `spike/prom-trace`: `tools/prom-trace/SPEC.md`, `promtrace.py`,
`test_promtrace.py` (4 unit tests, pass), `mkenv.py` and the plugin patch. The format is
two layers, nothing more:

- **Raw**, written by the emulator: JSON lines, a header with the schema name, then `io`, `cp0`,
  `cache` records with `n`, `ic`, `pc` and values as `"0x"` strings, and an `end` record.
- **Normalised**, made by the comparer: `io r|w WIDTH PA VALUE`, `cp0 OP [REG SEL VALUE]`,
  `cache OP VA`. Program counter, sequence, instruction count and device names are dropped. A
  run of reads of one register becomes one line with its last value. Both traces are cut where
  the serial transmit register (physical `0x1f390007`, MACE port A) has sent agreed text.

`promtrace.py` is standard-library Python, streaming: `norm`, `diff` (first difference with five
lines of context, exit 1) and `stats`. It handled the 370 MB files in about 15 seconds each pair.
The draft leaves out, on purpose: a `meta.json` (emulator revision, options, firmware and
framebuffer hashes) and the other channels in the design.

## 5. What the comparer needs next

1. **Timer reads.** The design's poll rule (collapse reads ending in a changed value) is not
   enough: a rebuild with different instruction counts reads different values of the free-running
   register at `0x14000038` at the end of each delay, and nearly every delay loop ends the same
   way. The comparer needs a per-machine table of time-dependent registers, whose reads compare
   as "a read happened here" without the value, and the delay's duration checked by a bound. The
   write that follows a delay is still compared. This is the largest open design point.
2. **Uart and the other channels.** The transmit stream is in the request stream (writes to
   `0x1f390007`) but the UART self-test loopback bytes are mixed in; compare the console log as
   its own channel. The flash and NVRAM store hash, memory hashes at sync points and hand-off are
   not drafted.
3. **A sync point that is part of the trace.** Cutting on console text works for this scenario
   only. For input scenarios the plugin should know the idle condition and stop the VM, so raw
   files end at the same instruction.
4. **A frame channel that means something.** The serial scenario has a black frame. The
   graphical console is a separate scenario: with `AutoLoad=Yes` and no disk the PROM sat at
   "Unable to boot; press any key" (screendump), polling PS/2 (`0x1f320018`, `0x1f320038`) and the
   RTC for 14.6 billion instructions in the unbounded run, so it needs scripted key input at a
   sync point. Pixel hashes are exact only if the cursor blink and any animation are quiescent
   (unknown).
5. **The substituted Rust build** has to run through the same `--pc-trace` plumbing; the plugin
   is firmware-independent. Whether our first-stage loader in Rust reproduces the 838 419
   `cache` operations in order is the first real test.
6. **Replace the register-handle hack**, and add `mfc0` (the PROM reads Count) if it turns out
   to matter.
7. **Record limits and disk hygiene** in the launcher: a default `dev limit` and a free-space
   check before a trace run.
8. **Cross-check on iris** and a second QEMU run per accepted scenario, as the design says.

## Chime seed

Requested as an optional addition: the initial noise-generator value of the start-up chime.
**Not available: audio does not initialise in this model.** In the run to the menu the PROM
reads the MACE audio status register at physical `0x1f300000` twice, through its read helper at
`0x81004d70` (at instruction 51 790 277 and 754 378 912), and gets `0x1` both times. The
chips page `platforms/ip32/prom-assets.md` (the commit named, `255dded9`, is not in the local
mirror; I read the page as of `04753a6d`) says the play routine returns at once when that
register's bit 1 is clear, and QEMU's `mace.rst` says bit 1 is "codec present". The routine and
the noise generator (`0x81000e08`, `0x81001368`) never ran: no instruction in the trace
reached them, and the console text never mentions audio. So no seed was observed (observed that
the status value was `0x1`; inferred that the model reports no codec because none is attached in
this launch). Run IDs: `prom-20261123T043553-147180` and `prom-20261123T043557-8e728a`, machine
options as in section 2. Getting the chime to play needs a codec attached to the model, which
the launcher offers only for a disk-boot run with WAV audio; I did not try it.

## Limits of this spike

- The O2 model's answers are the model's; this captures what the PROM asks, not what hardware
  would answer.
- One scenario, one PROM revision (4.18), one emulator build.
- The plugin has not been reviewed, linted for QEMU style or tested beyond the runs above; the
  GPR-by-number handle is unreviewed internals.
- The Launcher scratch worktree used for the patch was discarded; the patch lives on the shoji
  branch only.
