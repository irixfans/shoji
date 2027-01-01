# Origin PROMs: the exception handlers of the decompile-to-Rust pipeline

Ours, not SGI's: what a fault in a rebuilt IP27, IO6 or IP35 image does. SGI's PROMs go to their power-on diagnostics
monitor; ours returns from an armed fault buffer, and otherwise reports the fault and stops. Every vector reaches the runtime's `exception_entry`, which saves the
registers and calls the image's `recomp_exception`.

## Fault buffers

The PROM probes hardware that may not answer by arming a buffer first (IRIX's `setjmp`, `longjmp`, `setfault` and
`restorefault`). The armed buffer's address is kept in $f1, which SGI's handlers and ours read. A buffer is 11
doublewords: ra, sp, fp and s0 to s7.

- `setjmp(buf)` fills the buffer and returns 0. `longjmp(buf, value)` returns from that call again with `value`, or 1.
- `setfault(buf, old)` stores the armed buffer at `old` unless it is null, arms `buf`, and then is `setjmp(buf)`; a
  null `buf` only disarms. SGI's tests a zero word in its read-only data first and does nothing when it is set; ours does not.
- `restorefault(old)` arms `old` again.
- A fault with a buffer armed returns 1 from its `setjmp`. Breakpoints (our missing-routine traps and the compiled
  checks) and cache errors are reported instead, which is ours, not SGI's.
- The reset entries and the IO6 monitor's entry disarm first.

## Report

1. The processor-number register (Hub or Bedrock offset 0x20) takes Cause, the interrupted PC and BadVAddr, in that
   order. SGI's handlers leave the same three there for a logic analyser; QEMU logs the writes.
2. The lamps and the progress register take one byte: 0xc0 plus Cause's exception code (0xc9 a breakpoint, 0xc7 a data
   bus error), or 0xff when Status.ERL is set (cache error), where the PC reported is ErrorEPC.
3. The processor loops. A second fault during the report starts it again.

No console: the Hub's junk-bus UART is not fitted everywhere, and reading its status there is a bus error.

## Getting there

| Image | Vectors |
|---|---|
| IP27, IP35 | the image's own vector slots from offset 0x100 up, at the boot exception vectors. The slots below are the PROM's jump table and keep their routines |
| IO6 | the monitor runs under the CPU PROM's boot vectors, so `recomp_monitor_clear`, at the entry and at each restart, puts a jump to `exception_entry` at 0x80000000, +0x80, +0x100 and +0x180 and clears Status.BEV. Ours hold only until soft initialisation (`sn_soft_init`) sets Status.BEV again |

A CPU PROM's `.bss` is in its flash window, so the link puts the saved registers and the handler's stack at
0xa800000000104000, in the data cache lines above the boot stack. A fault before they are claimed, or during the IP27's
cache tests, is saved to lines that are not ours. One level only, and the cache error vector uses the same cached path,
which real hardware may not survive.
