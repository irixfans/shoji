# D-0029: The multiprocessor STOP 0x3B is a win32k start-up race, not a HAL fault; no HAL change was made

- Date: 2026-11-25
- Decided by: maintainer's call, on the Origin 200 notebook evidence
- Status: in force; the cause is confirmed on the Octane2 by RAM images and a quantum sweep (update 2026-12-19, third)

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

## Update 2026-12-19: the cause, from the Octane2 under single-threaded TCG

RAM images and gdb traces of `octane2-mp-desktop` boots with `-accel tcg,thread=single` (evidence `d0029-single-thread-20261219`) confirm the decision's cause and show the order in the guest's own code:

- Observed: the faulting routine in win32k (`0xDE0167AC`) loads the input desktop pointer from `0xDE1A1A5C` and reads offset 4 of it at `0xDE0167F8`. The pointer is 0 at the stop. Its only writer is the desktop switch routine (`0xDE0A924C`), which the raw input thread calls from its start routine after it takes win32k's resource.
- Observed (stops t5 and t8): winlogon holds win32k's resource; the raw input thread, priority 19, is in Wait on its second acquire of that resource, after winlogon had signalled it and re-taken the resource. In a heavily traced run that passed, the raw input thread switched desktop first. So the stop is the ordering this decision names: the raw input thread must queue on the resource before winlogon re-takes it.
- Observed: in the window between the raw input thread's "started" signal and its second acquire, `HalRequestIpi` was not called (a breakpoint on it hit 477 times elsewhere in the run, so it can fire). The kernel readied the thread on the idle processor without an interrupt; the HAL had nothing to deliver.
- Observed, the cause test: round-robin quantum `rr-kick-period-ns` against the stop, 8 boots each: 100 ms (default) 5 stops, 10 ms 5, 1 ms 0, 100 us 0. Four default multi-threaded boots: 0.
- Not checked: the resource's owner field was read with a layout inferred from the dump, and the Origin 300 sample (raw input thread Standby behind a running csrss thread, multi-threaded) is plausibly the same race but its interrupt state is not in a RAM image.

So the single-threaded stop is a QEMU scheduling artefact exposing a start-up ordering that win32k leaves open; neither the HAL, a driver nor the harness is at fault, and QEMU's round-robin scheduler is working as designed. For a single-threaded run, `-accel tcg,thread=single,rr-kick-period-ns=1000000` removed it in 16 of 16 boots with 1 ms or shorter. The launcher and checks stay on multi-threaded TCG. The Origin 300 note above does not change: nothing here finds a lost interrupt, and nothing here explains D-0040.

## Update 2026-12-23: the Origin 300 image again

The same image was read for the interrupt state. Both processors' request summaries are empty, and processor 1 was frozen at IRQL 1 with the priority 19 thread still in Standby. A dispatch interrupt that had arrived would have been taken at once at that IRQL. So either the kernel did not request one, or it had not reached processor 1 when the freeze request did and both were read together. The second would be a host scheduling delay or a lost interrupt line; the image cannot separate them. Reading the IP35 HAL and QEMU's Bedrock model found no way to lose one: the request is written before the line is raised, and the line is cleared before the request is read. **Unverified**: no traced hit exists. No HAL change.

## Update 2026-12-29: the ready-made Tezro disk

The release check of the shoji 0.1.3 Tezro disk stopped before the logon box, on the install guide's command (four R16000, 4 GiB, the stand-alone stage, multi-threaded TCG, QEMU `sgi-origami-11.1.90-24`). The same disk, firmware and command were then booted until two more stops had saved their registers and RAM (evidence `tezro-stop3b-20261229`).

| Boots of the disk | Finished | Reached the desktop | STOP 0x3B | RAM saved |
|---|---|---|---|---|
| The release check | 1 | 0 | 1 | no |
| The guide's command, unchanged | 14 | 13 | 1 | yes |
| The same with a QEMU timing plugin | 26 | 25 | 1 | yes |
| Total | 41 | 38 | 3 | |

About 7 percent, on a host with a load average of 155 to 185 on 224 processors. Three stops are too few for a precise rate, and another host may differ.

- Observed, in both images: the trap frame's PC is `0xDE0167F8`, `SetFMouseMoved+0x4c` in `win32k.sys` by the CD's symbols, and the routine's code matches the CD's file. The exception record is a read of address 4 on winlogon's thread. The null global is `grpdeskRitInput`, which `RawInputThread` had not set yet.
- Observed, in the traced stop: the interprocessor interrupt went out 0.06 ms after winlogon signalled the raw input thread, processor 1 took it after 268 ms, and winlogon read the global after 6.3 ms. In the 22 passing boots traced the same way the thread was awake within 0.75 ms. So the interrupt was late, not lost.
- Observed, against the wording above: processor 1 was not idle. In both images it was in NT's zero-page thread, which calls `HalZeroPage`. In three more traced boots some of those pages took up to hundreds of milliseconds, nearly all of them pages the host had to supply on first touch.
- **Inferred**: such a page held processor 1 in the traced stop. Whether writing all RAM before NT starts would lower the rate is **unverified**.
- The release check's own stop is the same fault by **inference**: it kept no RAM, but processor 0's stack pointer and fault address are those of the unchanged-command stop above.

The decision stands: the race is NT's, and the disk ships with the stop as a known issue.

## Update 2026-12-31: the host's huge pages

QEMU asks the host for transparent huge pages on guest RAM, and a host short of free 2 MiB pages compacts memory while the guest processor waits. The 0.1.3 Tezro disk was booted 80 times with the guide's machine, alternating, one job each and at most eight at once (evidence `ip35-host-huge-pages-20261231`).

| Huge pages for QEMU | Finished | Reached the desktop | STOP 0x3B | Median time to the desktop |
|---|---|---|---|---|
| On, as QEMU asks | 40 | 35 | 5 | 83 s |
| Off | 40 | 40 | 0 | 42 s |

- Observed: all five saved RAM images hold the exception record above, a read of address 4 at `0xDE0167F8`.
- The difference in stops is suggestive only: Fisher's exact test, two-sided, gives p = 0.055.
- **Inferred**: huge pages caused the slow first-touch pages of the 2026-12-29 update. No stop has been traced with them off.

The decision stands. The Tezro checks turn huge pages off for QEMU; the race is still there.

## Links

- [origint notebook 2026-11-25](../notebooks/origint.md)
- Evidence `ip35-host-huge-pages-20261231` (five RAM images, consoles, tally, scripts, README) in the evidence store
- Evidence `tezro-stop3b-20261229` (two RAM images, registers, timing traces, readers, README) in the evidence store
- Evidence `stop3b-origin300-20261218` (RAM image, console, reader script, README) in the evidence store
