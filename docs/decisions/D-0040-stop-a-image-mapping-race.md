# D-0040: The intermittent STOP 0xA in KeWaitForSingleObject is NT 4.0's own race in MiMapImageHeaderInHyperSpace; no HAL change was made

- Date: 2026-12-12
- Decided by: maintainer's call, on a saved RAM image of the stop
- Status: in force. Settles the "separate STOP 0xA" that [D-0029](D-0029-multiprocessor-stop-3b.md) left unverified

## Context

Multiprocessor guests stopped about one boot in fifteen with `0x0000000A (0x0, 0x2, 0x0, <ntoskrnl base + 0xA96CC>)` a little after CHKDSK, on the Octane (`0x801096CC`), the two-node Origin 2000 (`0x804F96CC`) and the Origin 200. The reruns passed, the serial log holds only the kernel's state at its call to `KeBugCheckEx`, and the RAM saving added to the harness on 2026-12-11 had never saved anything: the monitor reads the unquoted path after `pmemsave`'s size as a division by `scratch`, refuses the command, and `run-qemu.py` ignored the reply.

## Evidence

With the path quoted, one `octane-mp-desktop` boot of about 25 stopped and left its RAM (evidence `stop0a-20261212`). Reading it:

- `0x801096CC` is `KeWaitForSingleObject` at `+0x70` in NTKRNLMP.EXE build 1381 (kernel base `0x80060000`), the load of the wait object's type. The trap frame's saved stack pointer finds that function's frame, and its saved return address is `ntoskrnl+0xEA23C`, inside the function at `+0xEA170`.
- That function takes the PFN lock (`KeAcquireSpinLockRaiseToDpc`), and while the hyperspace PTE at `0xC0301400` is in use sets `MmWorkingSetList->WaitingForImageMapping` (offset `0x2C` of the working set list at `0xC0502000`) to the global event if it is null, frees the lock with `KiReleaseSpinLock` (IRQL stays at DISPATCH_LEVEL for the wait), then loads `WaitingForImageMapping` again as the argument of `KeWaitForSingleObject`. It is the image-header mapping routine, `MiMapImageHeaderInHyperSpace`.
- The routine at `+0xA4A70` is its counterpart. Under the PFN lock it reads the field, stores zero in it, clears the PTE, releases the lock and sets the event it read.
- In the dump the current process (`userinit.exe`) has the field at 0 and the PTE at 0. So the holder finished between the waiter's unlock and its reload, and the waiter passed null.

Two threads of one process must map image headers at the same time, and the second must lose its race in the dozen instructions between the lock release and the reload. The waiter stays at DISPATCH_LEVEL there, so only another processor can run the holder in it: a uniprocessor kernel cannot lose (inferred from the IRQL). The three recorded stops share the offset `0xA96CC` and the low bits of the stack pointer, so it is one fault.

## Decision

The HAL does not take part: the window is between two kernel instructions on either side of a PFN-lock release, and nothing the HAL provides (IPI, TLB shootdown, interrupt delivery) is on it. No HAL change was made, and the stock kernel file is not patched. It is the same kind of fault as D-0029's: an unsynchronised hand-over in the kernel that a real second processor rarely loses and a vCPU that the host deschedules for a few milliseconds loses more often. A later Service Pack kernel may have fixed it; **unverified**, none was tried.

`tools/bootcheck/bootcheck` names the stop in a failed check's problems when the log shows it (`known_nt_race`), so the stop is not mistaken for a model fault. Ruling 5 of the gap list applies: such a failure has a known cause and is not retried.

## Re-examination for a HAL-side avoidance (gap item IP27-09, 2026-12-18)

The saved RAM image of the Octane stop was read again for anything the HAL supplies between the lock release and the reload. Disassembly of NTKRNLMP.EXE build 1381 from that image (read locally; not committed):

- The release is `KiReleaseSpinLock`, one `jr ra` with a store of zero in its delay slot. Between its return and the reload of `WaitingForImageMapping` the waiter runs eleven instructions: two thread-pointer loads from the PCR, two byte stores into the thread (the wait IRQL and the wait-next flag), and the global's load. None calls out; the HAL is not entered. The acquire side (`KeAcquireSpinLockRaiseToDpc`) raises the IRQL inline, with Status and `PCR.IrqlMask` writes, and the window does not lower it.
- So the only HAL code that can run inside the window is an interrupt handler the processor takes there (clock, IPI, device). Those run at higher IRQL by design and any pass through them only lengthens the window, which the HAL cannot shorten. Masking them at DISPATCH_LEVEL would change guest-visible interrupt delivery to hide a kernel race, and a missed clock tick or IPI is a worse fault than this one.
- The holder is a thread of the same process on the other processor, scheduled by the kernel. The HAL has no say in which threads run concurrently; the only HAL-side way to stop two of one process running at once is to leave the second processor out, which removes the multiprocessor support the checks exist to prove.

No HAL-side avoidance exists: no ip27, ip30 or ip35 HAL change was made, and none is cut as a separate item. The stop stays a known-cause failure that is not retried. Rate counts remain the only honest measure, and none was taken for this item since nothing changed in the guest.

One cause of the high rate is a guess, **unverified** and not measured: the waiting path runs only when two threads contend, so in QEMU's TCG its translation blocks are usually translated for the first time inside the window, which costs far more than the eleven instructions the holder needs. If that is so the cause is the emulator's timing, not the guest's code; a HAL cannot warm another processor's translation cache without a guest-visible hack, and none was tried.

## Recurrences (rate counts)

Each row is one stop with this signature. A count is stops over runs of the same kind in one session, and a run is a Slurm job, which may hold several NT boots; a count taken from overwritten logs is a lower bound on the stops.

| Date | Check (machine) | Stop address | Count in that sitting | RAM saved |
|---|---|---|---|---|
| 2026-12-11 | `origin200-mp-setup` (Origin 200), first boot of the installed system | not recorded | one stop; every other two-processor boot of the pass reached the logon dialog | no |
| 2026-12-11 | `origin2000-mp2-prom-desktop` (two-node Origin 2000) | `0x804F96CC` | one of two runs | no |
| 2026-12-12 | `octane-mp-desktop` (Octane), run 15 and the saved run | `0x801096CC` | about one boot in 25 | the saved run only |
| 2026-12-18 | `origin300-serial` (Origin 300) | not recorded | the rerun after a first run that failed for another reason | no |
| 2026-12-18 | `origin2000-rad4km-mp2-setup`, Setup dependency of `origin2000-mp2-desktop` (two-node Origin 2000, two processors) | `0x801096CC` | one of four runs of that Setup check in the tree (the stopped one and three that passed); one of 27 multiprocessor guest jobs started from the tree that day | yes |
| 2026-12-19 | `octane-mp-desktop` (Octane, two processors) | `0x804F96CC` | one stop; the run's Setup dependency `octane-vga-mp-setup` passed (checkinstall 20 of 20) and no other run of the check was counted | yes |
| 2026-12-19 | `octane2-mp-desktop` (Octane 2, two processors), stopped in its Setup dependency `octane2-vga-mp-setup`, which the check re-ran to build its disk | `0x804F96CC` | one stop; a separate run of `octane2-vga-mp-setup` passed (checkinstall 20 of 20) and no rate was measured; evidence `stop0a-octane2-mp-20261219` | yes |
| 2026-12-19 | `origin2000-mp2-le-prom-desktop` (two-node Origin 2000, two processors), stopped in its Setup dependency `origin2000-rad4km-mp2-setup`, which the check ran to build its disk | `0x801096CC` | one stop; a separate run of `origin2000-rad4km-mp2-setup` earlier that morning passed checkinstall (18 of 18) and no rate was measured; evidence `stop0a-origin2000-mp2-le-prom-20261219` | yes |
| 2026-12-19 | `origin300-var` (Origin 300, two processors), the second NT boot, after `os_type.exe` restarted the machine | `0x801096CC` (`ntoskrnl+0xA96CC`) | one stop, in the second of the run's two NT boots; the first boot passed. The second-logon blob (`var COUNTDOWN is 7`) was never evaluated because the guest crashed first, so the variable is only half checked: the first boot printed `flash log: COUNTDOWN=7`; no rate was measured; evidence `stop0a-origin300-var-origin350-server-setup-20261219` | yes |
| 2026-12-19 | `origin350-server-setup` (Origin 350, four processors, NT Server), just after the logon dialog | `0x801096CC` (`ntoskrnl+0xA96CC`) | one stop; no other run of the check was counted and no rate was measured; evidence `stop0a-origin300-var-origin350-server-setup-20261219` | yes |
| 2026-12-22 | the kept `origin300-usb-setup` disk with `ioc3net`'s `BusNumber` edited to 0, booted through SGI's PROM (Origin 300, two processors) | `0x801896CC` (`ntoskrnl+0xA96CC`) | two stops in nine boots of that disk and settings, the first in a single run and the second in one of six run at once; `ioc3net` had found no adapter and was not loaded in the dumped one; evidence `ioc3-dual-ethernet-20261222` (stack and disassembly; the RAM image was not kept) | yes, not kept |
| 2026-12-28 | `origin300-chd`, the shoji 0.1.2 ready-made Origin 300 disk booted with the install guide's command (two processors) | `0x801096CC` (`ntoskrnl+0xA96CC`) in the instrumented boot; the release check's own boot stopped after logon with return address `0x80138460`, its code not captured | two stops in two boots: the release check after logon, then one instrumented boot after Ctrl+Alt+Delete; evidence `o300stop` | yes, the instrumented boot |
| 2026-12-30 | `origin350-dump` (Origin 350, two of four processors), after the network driver loaded and before the check's own STOP | `0x801896CC` (`ntoskrnl+0xA96CC`) | one stop in one run on `6219eed4d`; a run that morning on `7eb0c2284` passed | no |

The 2026-12-18 stop is the first on the two-node Origin 2000 whose RAM was kept, and it matches the Octane image: kernel at `0x80060000`, fault at `+0xA96CC`, saved return address `0x8014A23C` (`+0xEA23C`) and the hyperspace PTE address `0xC0301400` in the same kernel-stack frame. The one page directory the image holds (page frame `0x299`) has the hyperspace PTE at 0 and `WaitingForImageMapping` (offset `0x2C` of the list at `0xC0502000`) at 0, so the holder had already cleared both, as in the Octane image. That closes the step the first reading of this stop left undecoded; which process owns that page directory was not identified. The image, the run's log and the reader are in the evidence store under `stop0a-origin2000-mp2-20261218`.

The 2026-12-19 stop came after the logon dialog and before the logon batch wrote `FACTS.TXT` or `MPTEST.TXT`, so the missing desktop screenshot, `MPTEST` blob and `FACTS.TXT` are consequences of it, not separate failures. This Octane kernel loads at `0x80450000`, not at the `0x80060000` of the 2026-12-12 dump, so the comparable value is the offset: the fault address is `+0xA96CC` and the saved return address `0x8053A23C` (`+0xEA23C`) is in the kernel stack twice, with `0xC0301400` two words before the second copy. Physical `0x4F96CC` holds `beql` and the next word is `lbu v1,0(s2)` with S2 `0`. The code before the return address is `lw a0,0x2c(t4)` then `jal` to `KeWaitForSingleObject`, so the wait object is `WaitingForImageMapping` loaded after the lock release. Which process owned the faulting thread was not identified, and IRIX was not booted; neither is needed for a known-cause stop. The check was not retried. Log, RAM image and README are in the evidence store under `stop0a-octane-mp-20261219`.

The 2026-12-19 stop on `origin2000-mp2-le-prom-desktop` came in the Setup boot that builds the check's disk, so the check never reached its own little-endian PROM boot and has **no verdict**: the missing logon-dialog and desktop screens are consequences of the stop, not separate failures. The setup run had passed install (`install-done.ppm` was written, the `ioc3ser` loopback and `ioc3kbd` tests printed ok) and printed a row of dots before the stop, which by comparison with the earlier stops is the check-disk pass (not read from this log). The stop is `0x0000000A (0x00000000, 0x00000002, 0x00000000, 0x801096CC)` with the kernel at `0x80060000`, so the fault is at `+0xA96CC`. The saved registers hold V0 `0xD0000006`, A0 `0xA`, A1 `0` (the null wait object) and A2 `2` (DISPATCH_LEVEL). In the RAM image physical `0x1096CC` holds `beql` (`0x51e00009`) and the next word is `lbu v1,0(s2)` (`0x92430000`). The saved return address `0x8014A23C` (`+0xEA23C`, inside the image-mapping routine) is in the kernel stack twice, at image offsets `0x3310990` and `0x3310a44`, and the hyperspace PTE address `0xC0301400` is at `0x3310a3c` two words before the second copy. As on the other stops, the code before the return address was not disassembled again, the owning process was not identified and IRIX was not booted. `known_nt_race` in `tools/bootcheck/bootcheck` matches this signature (checked against the saved serial log, offline), so the check named it and was not retried; no HAL, check file or harness change was made. The check's verdict waits for the little-endian PROM cache self-test fix to land and for the multiprocessor Setup disk to build without hitting this race. Why `origin2000-mp2-le-prom-desktop` ran Setup again when a separate run of the same Setup check had passed was not looked into. If the race keeps blocking that disk build, a guest-visible workaround is a question for this record's owner and would need its own evidence; rerunning is not the answer. Log, RAM image and README are in the evidence store under `stop0a-origin2000-mp2-le-prom-20261219`.

The two 2026-12-19 stops on `origin300-var` and `origin350-server-setup` decode to the same words as the earlier ones, read again from the saved images with the kernel at `0x80060000`: the fault is at `+0xA96CC`, physical `0x1096CC` holds `beql` (`0x51e00009`) and the next word is `lbu v1,0(s2)` (`0x92430000`), with S2 `0` in the saved registers. The call site at physical `0x14A230` is `lw a0,0x2c(t4)` (`0x8d84002c`) followed by `jal` to `ntoskrnl+0xA965C` (`KeWaitForSingleObject`), so the wait object is `WaitingForImageMapping` loaded after the lock release. The return address `0x8014A23C` is in the kernel stack twice with `0xC0301400` two words before the second copy, in both images. `origin300-var` stopped in its second NT boot a few lines after the `ioc3ser` tests, so its check never saw the logon of that boot, and `origin350-server-setup` stopped within seconds of the logon dialog being shown and Return being sent, so its desktop screenshot and `FACTS.TXT` are consequences of the stop. The page directory was not walked, so the cleared `WaitingForImageMapping` and PTE were not seen in these two images, the owning process was not identified and IRIX was not booted. `known_nt_race` named both stops; neither check was retried and no HAL, check file or harness change was made. Logs, RAM images, the reader and a README are in the evidence store under `stop0a-origin300-var-origin350-server-setup-20261219`.

## Challenged and confirmed (2026-12-23)

A review asked whether a missed TLB flush or a lost interprocessor interrupt in our HAL could produce the same values. Seven saved images (Octane twice, Octane2, two-node Origin 2000 twice, Origin 300, Origin 350) were read for the other processors, which the 2026-12-12 reading had not done. NT's freeze request saves each processor's registers and whole TLB in its control block.

- In all seven, a second processor is inside the unmap routine's call to `KeSetEvent`, spinning on the dispatcher lock that the faulting processor holds. So the holder had not finished: it had zeroed the field and was about to signal. Its saved register holds the image-mapping event (a kernel global), the object the waiter meant to wait on, which the holder read from the field.
- In all seven, both processors' TLB entries for `0xC0502000` name the same frame as the page tables, and the field and the hyperspace PTE are 0 in memory. Over every entry of the two processors' current address space in the first Octane image, the differences are the two fixed PCR pages (not in the page tables) and one system-space entry whose PTE is free (**inferred**: NT flushes those late).
- The holder's `KeFlushSingleTb` sends the other processors a flush packet and waits for them. In all seven its control block still holds that packet (address `0xC0500000`) with an empty target set, and the call had returned: the interrupt was delivered and acknowledged. Every processor's request summary is empty.
- The HAL has no part in a TB flush beyond raising and taking the interrupt: the kernel does the flush. On IP27, IP30 and IP35 the pending bit is cleared before `KeIpiInterrupt` reads the request, so a request raised meanwhile is not lost.

So a stale translation or a lost interrupt does not explain the stop: the waiter read the zero that the holder wrote. Why the holder wins so often in QEMU is still a guess; the guess that emulated processors pay no cache-miss delay on the lock hand-over, where a real holder would, is as **unverified** as the translation-cache one above. No run was made and no HAL or model change.

Seen on the way, and unrelated to this stop because QEMU models no caches: the Octane kernel's PTEs carry cache algorithm 3 (non-coherent), where the Origins' carry 5 (coherent). On a real two-processor Octane that would need fixing; **unverified** on hardware. Fixed the same day: the reset paths set Config.K0 = 5 ([gap IP30-30](../status/gaps/ip30.md)).

## Alternatives rejected

- Idle or IPI changes in the HAL: nothing in them is in the window.
- Masking or delaying interrupts at DISPATCH_LEVEL, or starting the second processor late: the first hides a fault by changing delivery, the second removes the multiprocessor kernel's second processor.
- Patching the kernel at install time: the OEM disk rules forbid replacing a stock Microsoft file.

## Consequences

Multiprocessor checks can fail once in about fifteen to twenty-five boots with this stop. The failure is recorded with its known cause and is not retried (ruling 5). The 0x3B of D-0029 is still a separate fault. The harness now saves the RAM of a stop for the next unknown one.

## Links

- Evidence `stop0a-other-processors-20261223` (the readers and their output for the 2026-12-23 check) in the evidence store
- Evidence `stop0a-20261212` (RAM image, console, the reader scripts, README) in the evidence store
- Evidence `stop0a-octane-mp-20261219` (console, run log, RAM image, README) in the evidence store
- Evidence `stop0a-origin2000-mp2-le-prom-20261219` (console, run log, RAM image, README) in the evidence store
- Evidence `stop0a-origin300-var-origin350-server-setup-20261219` (consoles, run logs, RAM images, reader, README) in the evidence store
