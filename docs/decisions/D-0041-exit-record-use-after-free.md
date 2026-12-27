# D-0041: The two-node Setup stall is consistent with a use after free in NT 4.0's process exit; no HAL change was made

- Date: 2026-12-27
- Decided by: release lead's call, on RAM images and traces
- Status: in force

## Context

A two-node Origin 2000 install (`origin2000-mp2-prom-desktop`) can stop at Setup's last RunOnce step and pass when run again. In a stalled run RUNONCE faulted in `ExAllocatePoolWithTag` on a damaged free-list back link, and the exception handler returned without releasing the paged pool lock.

## Evidence

Evidence store `ip27-mp2-setup-stall-2026-12`.

- `PspExitThread` frees win32k's per-process record and only then clears the process's pointer to it, with no lock held across the two. A win32k input-idle wait on the other processor reloads the pointer and clears bit `0x20000` in the record.
- One traced run caught the order: processor 1 loaded the pointer, processor 0 freed the record, and processor 1 stored through the old pointer. The store was harmless that time.
- The damaged link of the stalled run is the live link with that bit cleared, at the offset the store would hit. The store that broke it was not traced.
- The store did not come through a stale translation, and the free sends no IPI and needs no TB flush. The IP27 HAL's IPI request, delivery, enable and mask tables were checked in the source, in the stalled run's RAM and in three hub traces.

## Decision

The HAL is not in the window: all the code between the free and the store is Microsoft's. No HAL change was made and no NT binary is patched. It joins the races of [D-0029](D-0029-multiprocessor-stop-3b.md) and [D-0040](D-0040-stop-a-image-mapping-race.md) as a [known issue](../release/known-issues.md): start the install again.

Not measured: whether the emulator's timing or the HAL's IPI and clock latency changes how often the race is lost. NT 4.0 Service Pack 4 media carries only Alpha and x86 trees, so no later MIPS kernel was tried.
