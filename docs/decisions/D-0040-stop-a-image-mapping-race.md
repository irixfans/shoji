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

`tools/bootcheck/bootcheck` names the stop in a failed check's problems when the log shows it (`known_nt_race`), so a rerun is not mistaken for a model fault.

## Alternatives rejected

- Idle or IPI changes in the HAL: nothing in them is in the window.
- Patching the kernel at install time: the OEM disk rules forbid replacing a stock Microsoft file.

## Consequences

Multiprocessor checks can fail once in about fifteen boots with this stop and pass on a rerun. The 0x3B of D-0029 is still a separate fault. The harness now saves the RAM of a stop for the next unknown one.

## Links

- Evidence `stop0a-20261212` (RAM image, console, the reader scripts, README) in the evidence store
