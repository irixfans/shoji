# IP27 CPU PROM 6.156, work package a: reset vector, exception vector and reset code (flash 0x00000-0x01a58)

Written from the PROM payload (version 6.156, built Nov 18 2003, 908,752 bytes, run in place from flash), read as
instructions, and from the stock request trace on QEMU's `origin200` (2,942,547 records, one processor, node 0).
Trace and emulator results are model behaviour, not hardware. All addresses are flash offsets; the code runs through
the reset-vector alias `0xffffffffbfc00000 + offset` (kseg1, before the PROM's own TLB entry). Grades: **established** =
read in the instructions and seen in the trace; **observed** = seen in the trace only; **inferred** = read in the
instructions only (the path did not run, or a meaning was deduced); **software expectation** = from a public driver or
datasheet; **unknown**.

## What the package covers

Three functions the stock run executes, rebuilt as hand assembly (`origint/prom/src/pk_a.rs`):

| Flash | Size | Stock behaviour |
|---|---|---|
| 0x00000 | 8 | The reset vector: jump to 0x00800, delay slot empty. Established. |
| 0x00380 | 8 | The general exception vector (Status.BEV set): jump to 0x0296c, delay slot empty. Observed: the stock run enters it once, at record 2,743,582, from code at flash 0x403d4 that crosses from the mapped window into the reset alias at this address (a deliberate jump, not a hardware exception; inferred). |
| 0x00800 | 0x1258 | The reset code, below. |

Not rebuilt, left as SGI's bytes because the stock run never executes them: the other words of the vector table (flash
0x08-0x5c are `j` words to routines at 0x1a78, 0x1c0c, 0x1c98, 0x1c3c, 0x2810, 0x2e30, 0x1c24, 0x1c2c, 0x1c34, 0x1c90,
then a `jal` to 0x2d3c at 0x58; 0x100, 0x200, 0x280 and 0x300 hold `j` words to 0x2a60, 0x2b54, 0x2c48 and 0x2f30; every
other slot from 0x108 to 0x37c, and the padding at 0x388-0x39c, is a `jal` to 0x2d3c), the configuration block at
0x60-0xa7 (data: see below), and the function at 0x0039c-0x00800 (never executed). The `jal 0x2d3c` slots are
inferred to be the unused-vector handler.

## Calling conventions and state

There is no stack and no RAM before the checkpoint chain reaches code 0x2a. The code keeps state in k0 and k1 (scratch,
reloaded for every step), v0, v1, a0 and a1 (the marker check and the kernel-restart check), the FPR `$f0` and `$f31`
(Status.FR and CU1 are set at entry), and CP0 LLAddr (register 17). Established.

- **LLAddr** receives the Status value found at reset (`mtc0 17`), and is read back once to decide NMI or not.
  Observed: Status at reset is 0x00400004 (BEV and ERL), written to register 17; Status is then set to 0x24400080
  (FR, CU1, BEV, KX; interrupts off, ERL clear).
- **`$f0`** is a flag word, cleared at the start of the second pass (0x0fa8) and given bit 1 at 0x18f8 once the
  early memory is prepared. Established that bit 1 is set; the later meaning of bits is outside this package (inferred:
  "early stack ready").
- **`$f31`** holds ErrorEPC from the start of the second pass (0x0fb0). Established for the move; its later use is
  outside this package. (The NMI and soft-reset code at 0x2420 and 0x2510 store the return address in `$f31`, inferred.)
- **Every call** is `jal` with the return address in `ra` to a routine reached through the reset-vector alias. The routines
  called in order are listed in the second-pass table; none takes arguments from this code except 0x3b10.

## Hub registers used (established unless marked)

Own node's Hub window through xkphys uncached, node-local I/O: `0x9200_0000_0100_0000` is the processor interface;
the same window at `+0x0121_0000` memory/directory, `+0x0122_0000` I2C and indicators, `+0x0160_0000` network interface
(QEMU manual, Hub page: window at 0x0100_0000, 8 MiB, every register 64 bits wide; offsets and names from Linux
`hubpi.h`, `hubmd.h`, `hubni.h`, software expectation).

| Address | Name (Linux) | What this code does |
|---|---|---|
| PI+0x020 | PI_CPU_NUM | Read, 64 bits: 0 for slice A, 1 for B. Observed 0 (node 0, slice A only in this capture). |
| PI+0x108 / +0x110 | PI_RT_COMPARE_A / _B | The PROM's progress register: one 64-bit store of a code per step, slice A at +0x108, B at +0x110. The register is a real-time comparator in the Hub; the PROM uses it as a scratch indicator (software expectation for the name, established for the use). |
| PI+0x028 | PI_CALIAS_SIZE | One 64-bit store of 1 (0x1140). |
| PI+0x418 | PI_ERR_STACK_ADDR_A | Read as the kernel-restart marker (see the second pass). |
| PI+0x420 | PI_ERR_STACK_ADDR_B | Read for the warm-restart marker "Rst0" (0x52737430); written once with it. Survives the restart. |
| MD+0x10 (0x0121_0010) | MD_PERF_CNT0 | Zero stored on the NMI path only (0x87c). Inferred (path not run). |
| 0x0122_0000 / 0x0122_0008 | PCF8584 S0 / S1 | The five-store init sequence below. |
| 0x0122_0050 / +8 | MD_LED0 / MD_LED1 | The indicator pair for machine type 0 (slice A at +0x50, B at +0x58). Inferred (not used here: the stock run took the other pair). |
| 0x0122_0080 / +0x20 | Origin 200 indicator A / B | The pair for any other machine type; slice A +0x80, B +0xa0. Observed. |
| NI+0x100 | NI_SCRATCH_REG0 | One 64-bit store of all ones (0xe94). |
| NI+0x008 | NI_PORT_RESET | One 64-bit store of 0x81 (0xee0), when the warm-restart marker is absent. |
| Flash+0x64 | config block: processor mode word | Loaded as a 32-bit word at physical 0x1000_0064 (through xkphys 0x9000_0000_1000_0064). Observed 0x1211a785. |
| Flash+0x90 | config block: machine type | 32-bit load; chooses the indicator pair. Observed value 0x1 in the stock trace on QEMU's `origin200`, though the unpacked payload holds 0 at flash 0x90 (the model's flash window answers differently there; why is unknown). |

## The macros SGI's code repeats

- **Progress store**: read PI_CPU_NUM, multiply by 8, add to PI+0x108, store the code, all 64-bit. 14 instructions.
- **Indicator store**: load the machine-type word; if zero, store the code at 0x0122_0050 + 8 x slice, otherwise at
  0x0122_0080 + 32 x slice. 31 instructions. (The slice number is read again from PI_CPU_NUM.)
- **Checkpoint**: a progress store, then an indicator store, with the same code.
- **Short pause**: a countdown of 128 passes (one `addi` per pass; no device access).
- **Settle pause**: a countdown of 27,746 passes (0x6c62).
- **Stop**: `jal` to 0x38fe0 (the PROM's processor-stop routine); inferred not to return.
- **I2C controller start-up**, in the order of the PCF8584 datasheet (software expectation): store 0x80 in S1 (+8), 0x7f
  in S0 (+0), 0xa0 in S1, 0x1c in S0, 0xc0 in S1; each a 64-bit store. Established; the values mean: reset, own-address
  register, select clock register, clock register, enable the serial output (inferred from the datasheet).

## Control flow of the reset code (0x800)

1. Read Status (CP0 12) into k0; write Status := 0x24400080; write the old value to LLAddr (CP0 17). (0x808-0x818)
2. Progress store, code 0x5e. Established.
3. Read LLAddr back, mask with 0x180000 (Status.SR bit 20 and Status.NMI bit 19). Both set: the NMI path (4). Otherwise
   (0xc20): if SR alone is set, branch to 0x2334, the soft-reset path, which is outside this package (inferred: it
   re-initialises the I2C controller, writes the progress code, reports through the monitor entry at 0x50c8, prints
   "Taking over pod mode" per the chips notes). If neither: the cold-start path (5). Established that the stock run takes the
   neither-bit path.
4. **NMI path** (0x868-0xc1c, never run: inferred). Store 0 in MD_PERF_CNT0; short pause by every slice; short pause by
   slice B alone (it reads PI_CPU_NUM and skips when it is 0); the I2C start-up; short pause by slice A alone (skips when
   PI_CPU_NUM xor 1 is 0); short pause by every slice. Then five indicator stores, each followed by a settle pause except
   the last: 0x3f, 0xcf, 0xf3, 0xfc, 0x31. Then read ErrorEPC (CP0 30), mask it with 0xffffffffffe00000, and compare with
   0xffffffffbfc00000 (the reset alias), 0xc00000001fc00000 (the mapped PROM window) and 0xc0000000_11c00000 (a third
   2 MB window, unknown which); any match goes to 0x2420 (inferred: the NMI hit the PROM itself), no match to 0x2510
   (inferred: the NMI hit the operating system). Both targets lie inside the function at 0x230c.
5. **Cold start** (0xc30-0x15ec). Established unless marked.
   - Progress 0x5f.
   - **Mode check.** Load the word at flash 0x64; write it whole to Config (CP0 16, 32 bits); read Config; compare bits
     15:0 of the readback with bits 15:0 of the word; if they differ go to the failure step. Read the flash word again;
     shift both it and a fresh Config read right by 16 and compare their low 9 bits (bits 24:16); if they differ go to
     the failure step. Bits 31:25 are never compared. Equal: continue at 0xd90. Observed: both agree (Config readback
     matches 0x1211a785 on the model), so the failure step does not run. **Failure step** (0xcd4, inferred): progress
     0xb4, indicator 0xb4, then the stop routine.
   - Pauses and I2C: short pause (all slices); short pause (slice B); the I2C start-up; short pause (slice A); short pause
     (all slices). Observed: slice A only, so the two slice-dependent pauses run as A skips the first and takes the second.
   - Progress 0x60. NI_SCRATCH_REG0 := all ones.
   - **Restart marker.** Load PI+0x420; compare it as a 64-bit value with 0x52737430 ("Rst0"). Equal: continue at 0xfa0.
     Not equal: store the marker in PI+0x420, `sync`, store 0x81 in NI_PORT_RESET. QEMU's Hub restarts the whole machine on
     that write (observed: the capture shows the reset code run twice, the second time through to 0xfa0). Checkpoint 0xa6 and
     the stop routine follow if the processor is still running (inferred: not reached).
6. **Second pass / checkpoint chain** (0xfa0 on). In order, the function called, the checkpoint stored before it:

   | Checkpoint | Call (flash offset) | Evidence |
   |---|---|---|
   | (none) | 0x01cd8 | Established. Sets Status again, writes codes 1 and 2, clears CP0 registers (TLB-less start). |
   | 0x5d | 0x0230c | Established. |
   | 0x03 | 0x05914 | Established; the chips notes call it the TLB set-up. |
   | 0x35 | 0x5ac50 | Established. Between 0x03 and 0x35, PI_CALIAS_SIZE := 1 (observed, 0x1140). |
   | 0x36 | (none) | Observed. Then the kernel-restart check, below. |
   | 0x04 | 0x030d4 | Established. Nonzero result: checkpoint 0x83 and stop. |
   | 0x05 | 0x032b0 | Established. Nonzero result: checkpoint 0x84 and stop. |
   | 0x0a | 0x03470 | Established. |
   | 0x0b | 0x034ec | Established. |
   | 0x0c | 0x0356c | Established. |
   | 0x2a | 0x03b10 with a0 = 0xa800000000100000, a1 = 0x100000, a2 = 0x8000 | Established. |
   | 0x2b | 0x58c3c | Established: the main routine, called with the stack pointer at 0xa800000000104000. |

   - Before the call at 0x03b10 is the checkpoint 0x2a; after it `$f0` bit 1 is set and sp := 0xa800000000104000 (cached
     address of physical 0x104000). Established. The call at 0x03b10 tags the 32 KB at 0x100000 (inferred, chips notes).
   - **Kernel-restart check** (0x12c8-0x12ec, inferred: the stock run takes the not-matching path). Load PI+0x418; if bits
     27:16 equal 0x0ead and bit 8 is set, skip the calls for checkpoints 0x04 and 0x05 (0x15f0). Otherwise run them.
   - After the main routine returns (never observed), indicator store 0x97 and the stop routine. Inferred.

## Unverified paths (read, not run)

The trial cannot show these, and the stock run does not take them; each was checked by reading and by the rebuilt
bytes being identical to SGI's: the NMI path, the soft-reset hand-off, the mode-check failure, the restart-marker
failure paths (0xa6, still running after the reset write), the stop after codes 0x83 and 0x84, the kernel-restart skip,
the stop after the main routine returns, and the machine-type-0 indicator pair.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). The NMI path (Status.SR and Status.NMI set at reset) with ErrorEPC in each of the three PROM windows and outside them, for slice A and slice B, 8 scenarios; each reaches `0x2420` or `0x2510` as read above. The rebuilt bytes equal SGI's, so this shows that the scenarios drive the path, not an independent check. The other paths listed above stay read-only.

## Not covered here

What the called routines do (0x01cd8 CPU/cache set-up, 0x0230c, 0x05914 TLB set-up, 0x5ac50, 0x030d4, 0x032b0, 0x03470,
0x034ec, 0x0356c, 0x03b10, 0x58c3c, 0x38fe0) and the code at 0x2334, 0x2420, 0x2510 and 0x296c (inside the function
at 0x0230c) belong to other work packages or are not executed. The configuration block at flash 0x60-0xa7 is SGI's data
and stays so; its use here is only the two words above.
