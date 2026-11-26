# What the shipped PROMs show about byte order at reset (Origin 200/2000 and Origin 300/350)

Status: trace of shipped firmware only, from the workstream approved in the owner's rulings
(replan section 10.1, item 10). Nothing was run and no hardware was touched. Not reviewed
by a second person.

Ratings: **observed** means read in the shipped image and cross-checked with a second
disassembler; **inferred** follows from observations; **unknown** is open.

## Answer

1. **The PROMs do not say which agent drives the R10000-family mode bits at reset.** Both
   the IP27 (Origin 200/2000) and IP35 (Origin 300/350, Fuel) CPU PROMs are only a
   consumer and a checker of the mode word. Neither one ever supplies it to the CPU.
   Unknown.
2. **Where a PROM states the word.** One 32-bit word at offset `0x64` of the node's boot
   flash, inside an 80-byte configuration record at `0x60` to `0xaf`. It is read as
   `0x10000064` on IP27 and `0x18000064` on IP35 (node-local uncached addresses), and
   both PROMs read it with a plain word load. Observed. On IP35 the board's own EEPROM
   text record also carries the word (key `CpuCfg0Reg`); the PROM copies it into the
   flash record when it builds one. Observed.
3. **Could a PROM we write set little-endian authentically?** It can state it: a word
   with bit 15 clear at flash `0x64`, and a reset vector that is a valid branch in both
   byte orders. Whether that changes what the CPU latches at reset depends on a
   hardware fact the PROMs cannot show (below). If a flash-replay path exists, the
   route is authentic. If the mode bits are strapped on the node board, no PROM can,
   and a little-endian word makes the stock early check halt with progress code `0xb4`
   (a big-endian CPU against a little-endian word). Unknown which.
4. **Consequence for the Origin firmware route.** Keep the emulator-only route
   (`x-cpu-byte-order`) as the labelled default, and build the rebuilt IP27 CPU PROM with
   the word and vector above. Adding Hub or flash replay to QEMU would invent hardware
   behaviour on current evidence, so it needs a separate decision.

## Images

All from the 6.5.30 firmware set. Addresses are the outer image's: byte `n` of the
payload is at `0x1fc00000 + n`, and later code reaches it through the `0xc000000000000000`
window.

| Image | Version string | SHA-256 |
|---|---|---|
| `ip27prom.img` / its payload | SGI Version 6.156, 18 Nov 2003 | `0dbd5d5f...` / `c2c69bf3...` |
| `ip35prom.img` / its payload | SGI Version 6.210, 26 Aug 2004 | `d74b4b7e...` / `55492438...` |
| `io6prom.img` / its payload (gzip) / inflated ELF | no version string read | `024d2f28...` / `c8a24935...` / `bf341a71...` |

Method: Ghidra 12.1.3 (the retools Ghidra image, retools `795639c`) for function
recovery and decompilation, used for navigation only; every address and branch quoted
below was re-read in `objdump` output and a Capstone listing. The reverse-engineering
repository `chips` (commit `92788a9e`) was read afterwards for register names and to
compare; its PROM-config notes agree with every address here that they also cover.

## The reset path (observed)

Both PROMs have the same early sequence, from the reset vector `j` at `0x1fc00000`.
It saves and sets Status, writes progress codes, tests the saved Status bits for a soft
reset or NMI, then on a cold start:

| | IP27 6.156 | IP35 6.210 |
|---|---|---|
| Flash word read | `0x1fc00c80` from `0x10000064` | `0x1fc006a8` from `0x18000064` |
| Write to Config | `0x1fc00c84` | `0x1fc006ac` |
| Compare bits 15:0, then 24:16, with the flash word | `0x1fc00c94`, `0x1fc00ccc` | `0x1fc006bc`, `0x1fc006f4` |
| On mismatch | progress code `0xb4`, then a call that stops the processor (`0x1fc38fe0`) | the same (`0x1fc50c34`) |

Findings from reading that path and the rest of the PROM text:

- It is the only Config write in startup code. The only other Config write anywhere in
  the executable text is the diagnostic monitor's register-store table (IP27 `0x1fc042f0`,
  IP35 `0x1fc03e14`), which can store to any CP0 register on an operator's command.
- Nothing on the cold-start path touches a Hub register that could carry mode bits. Its
  Hub accesses are the processor-slice read, progress-code and LED stores, and scratch
  registers.
  The public Bedrock register headers name no mode register either (`chips`
  `bedrock_pi`).
- The PROM text has no string or test about byte order. LED code `0xb4` is described in
  the PROM's own message table as "CPU and PROM modebits mismatch", so its author treats
  the CPU's bits and the flash word as two quantities that can differ.
- The IP27 PROM triggers one whole-Hub reset on its first cold pass, after the mode
  check (`0x1fc00e94` to `0x1fc00ee0`: it keeps a flag word in a processor-interface
  register, magic `0x52737430`, and stores `0x81` to a network-interface reset
  register). The IP35 PROM keeps the flag test but its branch lands on the next
  instruction, so it never resets. Whether a Hub reset reloads the CPU's mode bits is
  unknown.

## What `setmodebits` writes (observed, IP35 only)

The command is number `0x177` (table entry at `0x13f9c0`); its handler is `0x1fc202a8`
(handler pointer array at `0x167bc0`, entry `0x177 - 0x80`). It refuses on board class
`0x4000` ("Not implemented on IP34 platform"; gate at `0x1fc2032c`).

- It collects target nodes, and for each builds an 80-byte record with the routine at
  `0x1fc1f528`: defaults are the target's current flash record, the board EEPROM record
  (`0x1fc1f4dc`) or a board-identification table (`0x1fc1f3a0`). With the values flag it
  prompts for each field.
- It then reflashes the target's boot flash from the running PROM's image, 256 bytes at a
  time through the routine at `0x1fc1ef10`, replacing bytes `0x60` to `0xaf` of the first
  chunk with the new record, so the record's mode word lands at flash offset `0x64`. It
  disables the target's CPUs first and re-enables them afterwards; its closing message is
  "Restarting CPU(s); reset required".
- It never writes any Hub register to apply the word. The registers it does write are the
  CPU-enable registers (processor interface `+0x50`, `+0x58`) and the flash timing
  register that it loads from record words at `+0x2c` and `+0x3c`.
- **Nothing filters bit 15.** The field prompts edit bits 30 to 29, 28 to 25, 23 to 19,
  14 and 12 to 7, and never 15. But answering the CPU-type prompt with `MAGIC` takes a raw
  hexadecimal word (prompt "Enter raw mode bits"), stored unmasked at record offset 4
  (`0x1fc201ac` to `0x1fc201bc`). So a stock IP35 PROM can write a little-endian word to
  flash.

The IP27 CPU PROM has no `setmodebits`. It has `flash`, `fflash` and `powerflash`, and
its with-values editor carries the same raw prompt ("Enter raw MIPS mode bits",
`0x1fc1ca04`); I did not trace what it stores. The IO6 PROM's `flashcpu` asks an operator
for CPU MHz, Hub MHz, machine type and cache size and looks the answers up in a table of
known configurations (the same table as below, at ELF offset `0xa76c8`), or says "unknown
configuration use set manually with -F".

## Every shipped word is big-endian

Bit 15 is set in all 29 rows of the IP35 board table (`0x1fd52020`, stride 16), in all 8
populated rows of the IP27 and IO6 tables (`0x1fcd1fb8`, ELF `0xa76c8`), and in both
images' own default words (`0x5219a785`, `0x1211a785`). No row, default or prompt
produces a little-endian word. Observed.

## Why the question stays open

| Hypothesis (from `ip35-feasibility.md`) | What the trace adds |
|---|---|
| A. Mode bits strapped on the node or CPU board; flash word is a record | The compare exists, the PROM names two separate quantities, and the IO6 tool asks the operator to describe the hardware. None of that is needed if the hardware replays the flash word. |
| B. Hub or board replays the flash or EEPROM word at reset | The editor exposes bits Config cannot show (28:25, 29, 30, 31), the tool says "reset required", and the board EEPROM carries a `CpuCfg0Reg` field the PROM copies into flash. The same facts are needed under A, because `hinv` takes the tap from the flash word. |
| C. Config bit 15 is writable by software | The PROM's only startup Config write is consistent with either; the R10000 manual says the bits are reset-latched, and no R14000 or R16000 manual is held. The monitor's register store could test it on hardware, which is not proposed. |

The PROM cannot see the reset edge, so no further reading of it will separate A from B.

## What would settle it

- The L1 controller firmware, which drives per-node reset (`l1.bin` is in the firmware
  set; outside this trace's approval). The `chips` notes report no Config or mode path in
  it, but they cover strings and tables only.
- The nested BaseIO image inside the IP35 payload (not read here).
- Any Bedrock or node-board specification that describes reset configuration.
- A hardware test, which the owner has ruled out for now.

## Not done

- IP27 `fflash` and `powerflash` handlers and the IP27 editor's store were not traced.
- The Ghidra decompiler mis-recovered some functions (it missed handler `0x1fc1e8a8` and
  garbled one branch); the claims above rest on the disassembly, not on decompiled text.
- The command-to-handler array did not map cleanly for every command; only `cfg`
  (`0x173`) and `setmodebits` (`0x177`) were checked against their handlers' behaviour.
