# IP27 CPU PROM 6.156, work package n: indicator, real-time counter and context routines (flash 0x5aa30-0x5af80)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200`
(2,942,547 requests, from reset to the end of the banner line). Grades: **established** = read in the instructions and seen in the
trace; **observed** = seen in the trace; **inferred** = read in the instructions only; **unknown**.
Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the reset alias
(`0xffffffffbfc00000 + off`) early and the mapped window (`0xc00000001fc00000 + off`) later.

Hub registers below are the local node's, uncached XKPHYS `0x9200_0000_0100_0000 + Hub offset`. The boot flash is
`0x9000_0000_1000_0000 + flash offset` (the Hub's local boot window).

## Scope note

`fn_595cc` in `functions.txt` is not a function: 0x595cc is a branch target inside the large routine that starts at 0x58c3c
(frame of 1184 bytes, one caller at 0x019cc, epilogue at 0x59eb0, cold blocks up to 0x5a548, among them the executed blocks at
0x5a518-0x5a540). That routine straddles work packages m and n and is not rebuilt here. The functions between 0x5a7a0 and 0x5aa28
(error-reporting flash helpers, a timer-field encoder) never run before the banner and stay SGI's bytes.

## Leaf routines (all established, executed)

| Address | Behaviour |
|---|---|
| 0x5aa30, 0x5aa6c | Return 0 (empty hooks). |
| 0x5aa80 | Return the doubleword at `PI_CPU_NUM` (Hub offset 0x20): the processor's number on its node. 54 call sites. Clobbers v0 and at only. |
| 0x5ab14 | Progress indicator: write argument `a0` (doubleword) to this processor's indicator. First a word load at flash 0x90 (physical 0x10000090, the configuration block's machine-type word, non-zero on an Origin 200); then a doubleword load of `PI_CPU_NUM`; then, when the machine-type word is 0 (Origin 2000), store to `MD_LED0` (Hub 0x220050) + 8 * cpu, otherwise to Hub 0x220080 + 0x20 * cpu. Clobbers only k0 and k1. In the trace it runs 24 times with machine type 1 and stores to `0x9200000001220080`. |
| 0x5ac1c | Node number: doubleword load of `NI_STATUS_REV_ID` (Hub 0x600000), masked with 0xff00, shifted right 8. Clobbers v0 and at. Reads 0 in the trace. |
| 0x5ac50 | Real-time counter start-up, run once from the reset code (two call sites). Stores 0x10000 to `PI_RT_LOCAL_CTRL` (Hub 0x160), stores 0 to `PI_RT_COUNT` (Hub 0x30100), loads the doublewords at flash 0x78 and 0x80 (Hub clock Hz, real-time clock Hz of the configuration block), divides the first by the second (zero divisor traps with break 7), and stores `((q >> 1) - 1) << 1 | 0x10001` to `PI_RT_LOCAL_CTRL`. In the trace 90,000,000 / 1,250,000 = 72, so the store is 0x10047. Uses a1, a2, a3, v0, v1. |
| 0x5ad4c | Microseconds: doubleword load of `PI_RT_COUNT`, times 8, divided by 10 (hardware divide with a never-taken zero check on the constant divisor). Clobbers v0, a1, a2. 67 call sites. |
| 0x5ad88 | Delay of `a0` microseconds. Computes `a0 * 10 >> 3` ticks, reads `PI_RT_COUNT` once for the start, then reads it again until the read is not below start + ticks. Each pass of the loop first divides the counter's address by a2 (= 1) twice, with zero checks, leaving it unchanged; those are idle work. Clobbers a0, a1, a2, v0, at, LO; leaves a1 = the counter's address and a2 = 1. Observed: 883,475 counter reads at the loop's compare in the trace (folded into far fewer records). |
| 0x5ae34, 0x5ae40 | Read and write CP0 register 17 (LLAddr) as doublewords; the write ran twice, with 0. |

## Jump buffers (established for the code, observed for the stores)

A buffer is eleven doublewords: ra, sp, s8, s0, s1, s2, s3, s4, s5, s6, s7 at offsets 0 to 80.

- 0x5ae70 (save): store those registers in the buffer at `a0`, return 0. Observed as RAM stores of the buffer, 13+ times, with
  buffers near physical 0x103300 on the stack.
- 0x5aea4 (restore): reload them from `a0` and return `a1` at the saved ra, or 1 when `a1` is 0.
- 0x5aee4 (arm): reads the word at flash 0x74cd4 (a flag in the image's data, 0 in 6.156). When it is non-zero return 0 and do
  nothing. Otherwise, if `a1` is not null, store FP register 1 (as a doubleword) at `a1`; load FP register 1 with `a0`; if `a0`
  is not null continue into the save routine with `a0` as the buffer, which returns 0 to the caller. FP register 1 therefore
  holds the current handler's jump buffer (inferred: the register's other readers are not in this package).
- 0x5af4c (set plain): same flag test; when clear, execute `sync` and load FP register 1 with `a0`. The `sync` is a request the
  comparer sees (46 in the trace).

## Not rebuilt (never run before the banner)

0x5a7a0, 0x5a854 (two flash-write helpers that report a failure through the status-message routine), 0x5a908, 0x5a93c
(a node-targeted timer field encoder), 0x5aa28, 0x5aa38, 0x5aa9c (reads two configuration words), 0x5ab98 (indicator write for a
remote node), 0x5acd4 and 0x5acfc (clear and set bit 0 of `PI_RT_LOCAL_CTRL`), 0x5ad20, 0x5ae00 (countdown loop), 0x5ae10-0x5ae58
(CP0 register moves), 0x5af2c. They stay SGI's bytes.

## Timing

`PI_RT_COUNT` runs from the store in 0x5ac50. The PROM stamps later events with 0x5ad4c's microsecond value, so every instruction
executed after that store, in any rebuilt routine, moves those stamps; the stock run is the reference for instruction count as
well as order. A rebuild with a shorter delay loop moved a stored stamp by 24 microseconds.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_5ad88` for 0, 1, 100 and 5,000 microseconds against a ticking counter: every counter read and the return value match. `fn_5aee4` with the image's flag word set (the arming does nothing; the rebuilt bytes equal SGI's) was run as well. The zero-divisor trap in `fn_5ac50` is not modelled.
