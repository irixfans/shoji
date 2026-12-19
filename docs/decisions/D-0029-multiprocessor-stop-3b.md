# D-0029: The multiprocessor STOP 0x3B is a win32k start-up race, not a HAL fault; no HAL change was made

- Date: 2026-11-25
- Decided by: maintainer's call, on the Origin 200 notebook evidence
- Status: in force; the cause is inferred

## Context

Under single-threaded QEMU the two-processor Origin 200 stopped with 0x3B about 65 seconds in (29 of 32 boots), after the desktop was drawn and before Begin Logon. Under MTTCG it happened about 1 in 64 at host load 200.

## Decision

Root cause: a NULL read in `win32k.sys` while winlogon creates its first desktop. The raw input thread must be queued on win32k's lock before winlogon drops it. The kernel gives that thread to the other, idle, processor with no interrupt, so on QEMU it may not be running in the window. Nothing the HAL does is on the path (no IPI, no shootdown, and the shipped multiprocessor HALs idle the same way). No HAL change. The launcher and every check stay on MTTCG.

## Alternatives rejected

Making processor 0 run in the window (needs emulator-specific behaviour or a change to `win32k.sys`); MTTCG campaigns with no change to measure.

## Consequences

Single-threaded 32 of 32 cannot be met in the HAL. Unverified: the cause itself (one gdb stop on processor 1 passed 8 of 8, which fits but does not prove it). The separate STOP 0xA is settled by [D-0040](D-0040-stop-a-image-mapping-race.md).

## Update 2026-11-28

On the two-node Origin 2000 with trunk QEMU, single-threaded runs stopped with 0x3B in 5 of 6 boots (and 5 of 6 with `-icount`), and MTTCG passed 6 of 6. No HAL change was made. See the [notebook entry](../notebooks/origint.md).

## Update 2026-12-19: one RAM image of a stop on the Origin 300

`origin300-dump`'s Setup stage stopped with 0x3B in its first boot (the dump settings play no part: the stop came before the check's own work), and the harness saved the guest's RAM (evidence `stop3b-origin300-20261218`). Two processors, kernel base `0x80060000`. Reading it:

- Observed: the exception record (code `0xC0000005`, address `0xDE0167F8`, parameters 0 and 4) is a read of offset 4 of a null pointer in the image mapped at `0xDE000000` (RVA `0x167F8`); the global it loads, at `0xDE1A1A5C`, is 0. The current thread is winlogon's only thread, on processor 0, with a win32k thread structure. The image is win32k.sys by its shape only; the module list has no entry for it.
- Observed: processor 1's control block has as its next thread a System-process thread with a win32k thread structure, priority 19, in the Standby state, and one context switch. By shape (priority, owner process, win32k thread structure) it is the raw input thread; its start address is the generic system-thread one, so the identity is inferred. So when winlogon read the global, the thread this decision expects to set it had been chosen to run on processor 1 and had not run.
- Observed, against the decision's wording: processor 1 was not idle. Its current thread was a csrss thread at priority 13, Running. A thread of priority 19 in Standby behind a Running thread of lower priority needs processor 1 to take a dispatch request, which the kernel makes with an interprocessor interrupt that the HAL delivers (`HalRequestIpi`). "No IPI on the path" does not hold for this hit: the interrupt is on the path, and either it had not been taken yet or it was not delivered. One image cannot tell which (inferred from how the kernel hands a thread to another processor; the kernel's code was not read for this).
- Not checked: whether winlogon released win32k's lock after the raw input thread was queued (the lock's owner and waiters were not decoded), and whether the Onyx 350 stop in gap item IP35-07 is this routine.

The decision stands: no HAL change on one image. The next step is to find out whether processor 1 had the interprocessor interrupt pending, which a RAM image does not show; a trace of the interrupt's raise and take on a naturally occurring stop would. `bootcheck` names a two-processor 0x3B as this signature (`known_nt_race`), so the failure is recorded with this cause and is not retried. The log alone cannot show the win32k frame, so the note rests on what the three logs of this stop share: the frame list holds only the bug check's own call site (`ntoskrnl` offsets `0x99568` and `0x9956C`), where the stack walk ends when the fault is outside `ntoskrnl`.

## Update 2026-12-19: a different 0x3B on the Octane2

A different 0x3B on the Octane2 (`octane2-vga-mp-setup`, lsass, a freed registry key control block, fault in `ntoskrnl`) is not this win32k stop and has no recorded cause yet. Its frame list reaches other `ntoskrnl` routines and the faulting one, so `known_nt_race` no longer names it; it is an unexplained failure. See the [Octane status page](../status/ip30-octane.md#stop-0x3b-in-the-registry-on-the-octane2s-two-processor-first-boot-2026-12-19).

## Update 2026-12-19: the same stop on the Octane2 under single-threaded TCG

Four `octane2-vga-mp-setup` boots with `-accel tcg,thread=single` each stopped with 0x3B in the first boot of the installed system, in winlogon's thread, with the exception record of the Origin 300 sample (code `0xC0000005`, address `0xDE0167F8`, parameters 0 and 4) and the bug check's own frame only. 72 runs of the default multi-threaded TCG gave none (evidence `octane2-mp-setup-stop-3b-20261219`). The decision stands; the cause is still inferred.

## Links

- [origint notebook 2026-11-25](../notebooks/origint.md)
- Evidence `stop3b-origin300-20261218` (RAM image, console, reader script, README) in the evidence store
