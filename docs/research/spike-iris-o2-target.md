# Spike: iris as a verification target for the R5000 O2 PROM

Status: throwaway spike, unreviewed. Emulator only; no SGI hardware was touched. It answers whether
[the PROM-to-Rust pipeline](../designs/prom-rust-pipeline.md) can use iris as the first target for
the R5000 O2 (and the Indy and Indigo2), and tests the claim in
[the independent review](review-prom-rust-pipeline.md) (S7) that "iris has no run prom path, no
deterministic clock and no request trace". Companion to
[the iris little-endian spike](spike-indy-endian-iris.md).

Ratings: **observed** (a command in this note produced it; the command is given), **inferred**
(follows from the cited file and line), **unknown**. Every "observed" result is a result of the iris
model, not of hardware.

## Headline

- iris runs the stock O2 PROM 4.18 on an R5000 to the System Maintenance Menu, on serial and on the
  graphics console. The R5000 is the O2's default CPU in iris. The serial transcript was byte-identical in
  all three runs, and so was the screen after boot.
- The review's claim is wrong in two of three parts and right in effect for the third.
  iris does have a run path (a built-in PROM, `--prom FILE` for a raw 512 KiB flash or the installer's
  `.image`). It has no fixed-format request trace, but it has three text logs that carry most of the
  fields (below). It has a deterministic clock (`ci_clock`), but the O2's own clocks do not use it, so an
  O2 run is not deterministic. That last part is what matters: **two stock runs on the same iris build
  diverge at the 5,507th device access.**
- What iris cannot do today for a request-level comparison: record cache operations (zero lines on the
  R5000 O2), record all CP0 writes, run on a virtual clock, or give a repeatable CRIME rendering-engine
  status read. Each has a small fix (section 3).
- Recommendation: QEMU's `o2` is the primary verification target for the R5000 milestone, once the
  R5000 is admitted there. iris is the second emulator now, for the serial, screen and flash channels,
  which already work. Reasons in section 4.

## What was run

iris worktree `iris-o2-eval`, branch off upstream `main` at `26db7b58e`. No iris code was changed, so
there is no branch to push. Two builds through `tools/build-env/iris-build`, in the project container:

| Build | Command | Features |
|---|---|---|
| plain | `tools/build-env/iris-build --src <tree>` | `tlbvmap` (defaults), loop profile, 197 s from a seeded target |
| instrumented | `iris-build --src <tree> -- cargo build --release --bin iris --features developer,ci_clock` | adds `developer` and `ci_clock`; 3 min 10 s on top |

The default build has no `jitv2`, so every run below used the interpreter. The runs used a 64 MiB empty
`scsi1.raw` and an empty `cdrom4.iso` (iris refuses to start without the configured disks), 256 MB of
RAM, no network on the O2 and NAT on the Indy (the Indy refuses `mode = "off"`), and the
`[machine] profile`/`cpu` keys. Headless means serial console; the graphics runs used `--ci` with
headless off, which renders offscreen with no window.

## 1. The O2 (IP32) in iris

### Machine model (observed from `src/` and a run)

iris describes the board in `src/ip32.rs` (physical map and bus) and `src/ip32_machine.rs` (CPU, threads,
config). `docs/o2-ip32.md` says it runs IRIX 6.5 to the desktop. Devices present:

| Block | iris file | State |
|---|---|---|
| CRIME: memory banks, interrupt controller, timer, 64-bit register file | `src/dev/crime.rs`, `crime_mem.rs` | modelled; reports revision 0xa1 for every CPU (`crime.rs:59`) |
| CRIME rendering engine (MTE and primitives) | `src/dev/o2gfx.rs` (5,142 lines) | modelled, on its own host thread |
| GBE display engine, scan-out from RAM | `src/dev/o2gfx.rs` | modelled |
| VICE | `src/ip32.rs` `Stub` | register stub that keeps stores; IRIX probes it |
| MACE: ISA block, interrupt cascade | `mace.rs`, `mace_isa.rs` | modelled; registers with no model go to a `Stub` that keeps stores |
| MACE UST timer | `mace_ust.rs` | modelled, host clock (section 3) |
| MACE PCI host bridge, PCI bus, option slot | `mace_pci.rs`, `pci.rs` | modelled; NVMe card in the option slot |
| Serial: com0, com1 (16550-style) and serial DMA rings | `mace_uart.rs`, `mace_sdma.rs` | modelled; TCP, log file, or in-process for `--ci` |
| PS/2 keyboard and mouse | `mace_ps2.rs` | modelled; absent with `headless` |
| RTC and RAM (DS1687) | `ds1687.rs`, `battery_clock.rs` | modelled; persisted beside `nvram` as `.rtc` |
| 1-Wire ID chips (MAC address, DS2502) | `mace_id.rs`, `dev/w1/` | modelled |
| Flash holding the PROM and its environment | `ip32.rs` `O2Flash` | modelled; writable; saved to the `nvram` file |
| Ethernet (MAC-110) | `mec.rs` | modelled, NAT or pcap or stream |
| Audio (AD1843 codec, ring DMA) | `mace_audio.rs` | modelled |
| SCSI: two AIC-7880 buses | `aic7880.rs` | modelled; disks, CD-ROMs, CHD, overlays |

Unmapped accesses are recorded: `Misses` (`src/ip32.rs:395`) keeps the first 64 distinct addresses with
the PC that touched them.

### R5000 (observed)

- It is the default: `ip32_machine.rs:165` lists `R5000_180`, `R10000_250`, `R12000_400`, default
  first. Select with `[machine] cpu = "r5000"` or `--cpu r5000`.
- PRId reads `0x2321` and Config `0x00c286f3` mid-boot (`cop0` monitor command).
- Limits, from the source (inferred): the R5000 part has `l2_kb = 0`, "its cache is not modelled"
  (`src/cpu/parts.rs:41`). All three O2 CPUs run the shadow cache model, so loads and stores go straight
  to memory and CACHE operations have no effect on what the guest reads (`docs/o2-ip32.md`, "CPU,
  memory and clock"). Whether an O2 R5000 had a secondary cache module is **unknown** here.
- CRIME revision is fixed at 1.1 for all three CPUs (`crime.rs:55-59`). The QEMU spike note says an R5000
  O2 most likely has CRIME 1.1 and an R10000 one CRIME 1.5 (inferred there). iris does not vary it.

### Stock PROM 4.18 (observed)

The PROM iris embeds is `data/proms/ip32.deflate`, catalogued in `data/proms/proms.toml` at
sha256 `11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c`, 431,872 bytes. The stored
payload inflates to 431,616 bytes, which is that size less the installer's 256-byte header (inferred
that it is the same image: I did not hash the original `.image`, which is not on this host; `iris-prom
pack` checks the hash when it builds the file).

Serial, `headless = true`, `cpu = "r5000"`, built-in PROM, empty flash:

```
iris --config o2.toml          # log: serial_log = "serial.log"
```

Reaches `Option?` after 6.1 to 6.7 s of wall time (three runs). The log, kept in
[iris-o2/o2-r5000-stock-4.18-serial.txt](iris-o2/o2-r5000-stock-4.18-serial.txt):

```
dks0d1s0: volume header not valid
Warning: unrecognized volume header type.
Cannot connect to keyboard -- check the cable.
Cannot open keyboard() for input
                         Running power-on diagnostics...
System Maintenance Menu
1) Start System  2) Install System Software  3) Run Diagnostics  4) Recover System
5) Enter Command Monitor
Option?
```

All three serial logs have md5 `243ba7e2697e35afec11e6cabcf778f6`.

Graphics, `--ci`, headless off, started with the monitor's `machine-start`, then `o2 shot PATH`:
the PROM shows "Cannot load /sash ... Unable to boot; press any key to continue" because the disk is
empty ([screenshot](iris-o2/o2-r5000-stock-4.18-unable-to-boot.png)). After `o2 type x` the graphical
System Maintenance Menu with "Welcome to O2" appears
([screenshot](iris-o2/o2-r5000-stock-4.18-menu.png)). The dialog screenshot has the same md5 in two
separate runs (`3fdc19fc58056f62100b2bbd7c66b4c8`).

## 2. Indy and Indigo2 (IP24, IP22), briefly

CPUs (`src/machine.rs:25`): `R4400_150` and `R5000_180_EARLY` (rev 1.0), both boards; the IP28 Indigo2
takes the R10000. PROMs (`data/proms/proms.toml`): IP24 5.3 Rev B10, IP22 5.3 Rev E. Newport is the
default graphics board, with GR2 and IMPACT options.

Observed, serial, headless, built-in PROM, empty disks, time to `Option?`:

| Machine | CPU | Wall time | Serial log md5 |
|---|---|---|---|
| `indy_ip24` | r4400 | 3.6 s | `0913028a617b26d310a0b020a41c4bac` |
| `indy_ip24` | r5000 | 3.8 s | same |
| `indigo2_ip22` | r4400 | 5.2 s | same |
| `indigo2_ip22` | r5000 | 4.7 s | same |

The Indy text is the same menu, plus "Cannot open video() for output". Graphics (`--ci`, Newport): the
Indy reaches the same "Unable to boot; press any key" dialog
([screenshot](iris-o2/indy-ip24-r5000-stock-5.3-unable-to-boot.png)). My `key type x` and `key Return`
did not move it on in two attempts, so the Indy graphical menu is **not established** here. Three
screenshots at the same wait in three runs had three different md5s, so Indy frames are not repeatable
by wait alone (cause not investigated).

## 3. Verification readiness

Where the pipeline's needs come from: the
[observable surface](../designs/prom-rust-pipeline.md#7-compare-shoji) and
[nondeterminism table](../designs/prom-rust-pipeline.md#6-capture-origami-on-qemu).

### 3.1 Recording every access

| Need | What exists | Where | Missing |
|---|---|---|---|
| Device requests: order, address, width, direction, value | `phys trace on`: one `println!` per access reaching the bus: `PHYS32 Read 1fc00000 -> 10000011`. Observed on the O2: 1.76 M lines in 2 s | `src/physical.rs:995-1077`; plain builds (not `lightning`) | writes to stdout, no PC, no virtual time, not machine readable. Skips CPU RAM through the cached view (inferred from `ip32_machine.rs:228-241`) |
| Same, with program counter | `log mips mask mem` with `log mips file F` in a `developer` build: `Uncached Write64: PC=… VA=… PA=… Val=…`. Observed: 1.38 M lines in 4 s on the O2, 28.6 M lines (3.0 GB) in 20 s | `src/cpu/mips_exec.rs:5676`, `:5808` (`dlog_dev!`) | CPU accesses only (no DMA); only uncached ones; developer build; slows the guest so much the PROM had not reached the menu after 20 s |
| TLB writes | same log, `mask tlb`: `TLBWI: Write Index 47 …` | `mips_exec.rs` | none for this purpose |
| CP0 writes | `mask cp0` printed 141 lines in 4 s, all `ip28ehi`/`ip28tlbw` (EntryHi, TLB) | `mips_exec.rs:7742`, `:8212` | most CP0 registers (Status, Config, Count, Compare) are not logged; the condition is R10000-only (`C::R10K_CACHE_OPS`), so on R5000 the lines come from TLB paths only |
| Cache operations | `log l1i\|l1d\|l2c mask op`. Observed on the O2 R5000: 6,531 `l2c` lines of `shadow: Index_Store_Tag(PD) raw=0x09 va=… arg=…` in 4 s, but **0 lines for `l1i` and `l1d`**, so the R5000's primary-cache operations are not reported | `mips_cache_shadow.rs`; `mips_cache_v2.rs` | the primary-cache ops on the shadow model; one log line per CACHE instruction does not exist |
| Per-instruction state | `trace start FILE` in a `developer` build, fixed-size binary records | `src/cpu/trace.rs` | not a device-request log; GPRs and a few CP0 registers only |
| Device-specific | `crime touched`, `crime irqlog`, `crime trace FILE` (with `gputrace`), `ps2 debug`, `scsi debug`, `pci` log module | `crime.rs`, device files | per-device text, no common format |

Smallest change, the iris way: (a) one `dlog_dev!` at the top of `exec_cache` (`mips_exec.rs:7288`),
logging PC, operation, virtual and physical address, under the existing `LogModule::Mips` mask with a
new `cache` category; (b) the same for `MTC0`/`DMTC0` with a `cp0w` category that is not R10000-only;
(c) turn `Physical`'s `trace` flag into a lock-free ring writer of `(seq, pc, addr, width, dir, value)`
records that the monitor dumps as JSON lines, replacing `println!`. `LAST_PC` already exists for this
(`ip32_machine.rs`, used by `Misses`). Estimate (inferred): 40 to 80 added lines. The CPU only touches
these paths when a relaxed atomic is set, which is how `trace` already works, so there is no cost on
the hot path.

### 3.2 A deterministic run

| Need | What exists | Where | Missing |
|---|---|---|---|
| Instruction-counted clock | `ci_clock` feature: CP0 Count and Compare follow `hot.cycles`; the Indy's DS1386 and 8254 follow it through `chip_clock::Clock` | `mips_exec.rs:2587`, `src/dev/chip_clock.rs`, `FEATURES.md:28` | O2 devices do not use it: MACE UST reads the host clock (`ip32_machine.rs:304` `use_host_clock`), the DS1687 stamps `Instant::now()` (`ds1687.rs:260,355`), the UART polls with `Instant::now()` (`mace_uart.rs:59`), GBE timing interrupts come from the host `TimerManager` thread. On the Indy the MC's RPSS, refresh and watchdog counters read `get_host_ticks()` (`mc.rs:578`) |
| Repeatable device behaviour | none | | CRIME's rendering engine runs on its own host thread. The PROM's one status read after its memory clear (`bfc0662c` reading `0x15004000`) returns a value that depends on how far that thread got |
| Seeded RTC | `[rtc_offset]` moves the start by years..seconds relative to **host now**; a saved `.rtc` reference adds host time elapsed since the save | `config.rs:2060`, `battery_clock.rs` | an absolute start time; under `ci_clock`, no host time at all |
| Seeded NVRAM | the `nvram` file is read at start and written when the guest writes; a prepared 512 KiB file seeds the environment. `[[nvram]]` entries seed variables in test configs | `ip32.rs`, `tests/irix/boot-irix6530-o2.toml` | none for a fixed seed; hash the file before and after |
| Machine identity | `[network] mac` sets the 1-Wire address | `ip32_machine.rs:189` | none |
| Input at fixed points | `bp add PC`, `wait`, then `o2 type TEXT` / `o2 key` / `screen`/`key` commands while stopped. Observed: breakpoint at `0xffffffffbfc00524` stopped there with `wait`, 1 hit | monitor | triggers by instruction count; one attempt at a post1 address (`0xbfc04408`) never hit in 20 s, so a PC chosen from the stock capture must be one the CPU really fetches |

**Observed: two stock runs are not identical.** Two 4-second `developer` runs on the O2 R5000, uncached
CPU accesses logged with `log mips mask mem`, diverge at access 5,507 (PC `0xbfc0662c`, PA `0x15004000`,
CRIME's rendering-engine window): `0x00100000` against `0x1e000000`. With that window filtered out, the
next divergence is at device access 1,935, a read of MACE's UST at PA `0x1f340000`: `0x002c74b9`
against `0x003241dc`. The serial and screen channels did not diverge in the same runs, so this
matters for the request channel, not for the console.

**Observed on the Indy** with `ci_clock,developer`, `indy_ip24` R5000, two 5-second runs: the first
divergence is at the 15th access (`PA 0x1fa01004`, the MC's RPSS counter). After removing that register
the next is at access 371,970 (an MC read at `0x1fa0204c`: `0x40` against `0x48`). So `ci_clock` alone
does not make an Indy run deterministic either.

Smallest change, the iris way: put MACE UST, the DS1687 and the MC counters on `chip_clock::Clock`,
which already swaps host time for the cycle count under `ci_clock` (the Indy's 8254 and DS1386 do this
today, `pit8254.rs:7`, `ds1x86.rs:8`). `MaceUst` already has an instruction mode (`advance_to`, used in
`src/ip32/tests.rs:259`), so on the O2 it is a matter of not calling `use_host_clock` under `ci_clock`
and feeding it the cycle pointer. For the rendering engine, a `ci_clock` mode that finishes each MTE
and primitive before the CPU's next bus access. An absolute `rtc_epoch` for the DS1687 under
`ci_clock`. Estimate (inferred): 100 to 200 lines in all, spread over six files; the rendering-engine
change is the one that needs care.

### 3.3 Screenshots, hashes, transcripts

| Need | What exists | Where | Missing |
|---|---|---|---|
| Framebuffer screenshot | O2: `o2 shot PATH` (PNG, 1280x1024), also through `[o2] control_port`; Indy: `screen shot PATH`; both work headless-with-`--ci` (observed) | `ip32_machine.rs:1186`, `hostinput.rs:587`; `iris-ci screenshot`, `screen-wait GOLDEN.png` (not built in this spike) | none |
| Hash | `vpro hash`, `kona hash`, `mgras dump` exist; **none for the O2 or Newport.** A hash of the PNG file works: identical dialog frames gave identical md5 across runs | `debug.md` | `o2 hash` printing a SHA-256 of the RGBA frame, about 10 lines, like `vpro hash` |
| Serial transcript | `serial_log` tees port 1 to a file (`serial_log_overwrite = true`); `iris-ci serial-wait` for scripted waits | `config.rs`, `serial_host.rs` | none; the log is written as the machine runs and was complete only after the process exited in my runs |
| Persistent stores | `flash.bin` (524,288 bytes, the whole flash), `flash.bin.rtc` | `ip32.rs` | none; hash both |

### 3.4 Boot a raw flash image in place of the stock PROM

Observed: `prom = "raw512.bin"` (stock payload padded to 524,288 bytes with `0xff`) logged
`Loaded PROM from raw512.bin`, reached the menu and produced the same serial md5 as the built-in PROM.
`src/dev/prom_image.rs` accepts a raw 512 KiB flash, the installer `.image` (256-byte header) and the
version-six container; it refuses a raw file of any other size (`ip32_machine.rs`, "not a whole
524288-byte flash"). So a flash built by our packer, with SGI's `sloader` replaced and the rest kept, can
be passed with `--prom`. Nothing is needed. Not tried here: a modified image.

## 4. QEMU's O2 against iris's, for this purpose

QEMU facts come from the project's own documents and the review; the nested QEMU tree is not checked out
in this worktree, so I did not run QEMU. They are **not re-observed**.

| Need | QEMU `o2` today | iris O2 today |
|---|---|---|
| Stock 4.18 to menu, serial and graphics | yes, on R10000/R12000 (`docs/NOW.md`, "Experimental O2 components") | yes, on R5000, R10000, R12000 (observed above for R5000) |
| R5000 | only on a spike branch (`sgi-origami-o2-le-spike`, held): the CPU model exists, admitting it is small, but CRIME revision, EC/EP inputs, secondary-cache ops and failed-store behaviour are open ([spike](spike-o2-little-endian-qemu.md), "R5000"). The owner is adding it | default CPU |
| Request trace with PC, width, direction, value | design claims `tools/launcher run prom --trace` plus an extended `tools/plugins/pc-trace.c`; whether the plugin API returns I/O values is **unknown** (design, "Capture sources") | text logs, no fixed format, no cache or full CP0 (section 3.1) |
| Deterministic clock | `--icount`, `--rtc vm`, `--state` on `tools/launcher run prom` (`review-prom-rust-pipeline.md`, "What I checked": ran `--help`); not shown to give identical traces on the O2 | `ci_clock` exists but misses the O2's clocks; observed divergence at access 5,507 |
| Screenshot, hash | QMP screendump | `o2 shot`; hash missing |
| Flash, RTC seed | `--state DIR` | `nvram` file and `.rtc` |
| Launcher | `tools/launcher run prom` | none: `grep -i iris tools/launcher.d/run/prom.py` finds nothing; direct `iris` invocation only (observed). `tools/launcher install irix --emulator iris` exists for Indy installs |
| Reviewed hardware pages and qtests behind the device models | yes (manual pages, qtests, independent review) | no: derived "from observing the PROM's own behaviour" (`src/ip32.rs` header), some files ported from QEMU (`mace_id.rs`) |

### Recommendation

**Primary target for the R5000 O2 milestone: QEMU's `o2`, once the R5000 is admitted. iris is the second
target, used now for the serial, screen and flash channels.**

1. The method is request-stream identity under a deterministic clock. QEMU already has the launcher
   options for the deterministic clock and state and a plan for the trace. iris needs about five
   changes in section 3 before one stock run reproduces itself: today it does not (observed). The R5000
   work in QEMU is in progress and is small (spike, inferred); the iris work is new.
2. iris's O2 is not independent evidence for the request channel. Its devices were written to make this
   PROM run, and parts were ported from QEMU. Agreement between the two says less than the design
   hopes; a disagreement is a model question either way.
3. Neither emulator models the R5000's cache. iris's CACHE operations do nothing to memory, and QEMU's
   secondary-cache behaviour for the R5000 is open. The cache-operation channel cannot prove cache
   correctness on either; on hardware that is still unknown.

Use iris now for what works today and needs none of the five changes: the serial transcript, the
screen after boot (hash the PNG), the flash and RTC files, and "reaches the menu" with a substituted
`sloader` on an R5000, which QEMU cannot do until the R5000 lands. If the owner wants iris as the first
request-level target instead, do these first, in this order: the O2 clocks on `chip_clock::Clock`, the
rendering-engine ordering, then the cache and CP0 log lines and the structured access log.

Open items this spike did not settle: whether an iris run is deterministic after the clock changes
(untested); the Indy graphical menu; behaviour with `jitv2` (all runs were interpreter-only);
whether QEMU `--icount` runs of the O2 are identical (not run).

## Reproduction

Run directory in the iris target pool; each run was `tools/build-env/iris-build --src <tree> -- bash -c
'/target/run/<dir>/<script>'`. Configs were `headless = true`, `no_audio = true`, `banks = [128, 128, 0,
0]`, `[machine] profile = "o2_ip32"`, `cpu = "r5000"`, `[network] mode = "off"`, with the monitor on a
private port. Times are wall time on a busy shared host, so treat them as order of magnitude.
