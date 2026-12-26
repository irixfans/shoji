# vixnt loader boot-check: why the loader sometimes ran twice (2026-11-28)

Question: shoji's docs audit saw the milestone 1 and 2 `boot-check` fail once and pass once on `visws540` with the real
PROM 1.1005: both PROM-console crops did not match (blank background), the COM2 checks passed, and COM2 showed the loader's
output twice. Is that a reset, a second launch, the harness, the PROM or the model?

All runs are on the `visws540` model with PROM 1.1005, `x-gpu` off (the default), no GPU involved.

## Answer

1. **It is a second launch of the loader by the PROM, not a reset.** After the loader returned (its `exit status 0` line), the PROM
   showed its menu and the harness's later keys ("1", Enter) started the loader again. In the failing audit run the screen was
   captured while the second launch was starting (the PROM's blank background, the first launch's lines already on COM2).
   No guest reset or triple fault appears in any run: `-d cpu_reset` shows the same two start-up resets in every run, clean or not
   (`runs/*/*/cpu-reset-count.txt`: 47 runs with the flag, all 2, including the double launches), and a reset would put the PROM through its 4 s of self-test, which
   the timelines never show after Esc.
2. **Why the loader ran twice: a race between the harness's Esc tap and the PROM, not a model bug.** `boot-check` taps Esc as
   down, 0.15 s, up. On the Esc the PROM leaves its diagnostics screen and starts the Welcome menu. When Esc is
   still down at that moment the PROM shows the Welcome menu and waits (the path `boot-check` is written for: "1" selects Start
   System, Enter boots). When Esc is already up, the PROM goes straight to its autoboot countdown (`AutoLoad=Yes`, `CountDown=3`
   in the seeded environment), the loader runs about three seconds after Esc, and the harness's "1" and Enter then answer the
   exit prompt and the menu and start the loader a second time. Measured on the model, key-down to key-up gap against the PROM's choice:

   | Esc down to up | runs | straight to autoboot (loader runs twice) |
   |---|---|---|
   | both events in one QMP call | 4 | 4 |
   | 0.05 s | 6 | 6 |
   | 0.10 s | 6 | 5 (the sixth was inconclusive at load 550: no banner, no menu in 25 s) |
   | 0.15 s (`boot-check`'s tap) | 12 (audit build, `trace-audit-qemu`) | 1 |
   | 0.15 s | 2 (current tip, `trace-base`) | 1 |
   | 0.15 s, unmodified `boot-check` | 12 (current tip, `orig-newbuild`, banners=2 in runs 02, 05; the 3 "never started" runs are item 3) | 2 |
   | 1 s | 4 | 0 |
   | 3 s | 4 | 0 |
   | held (no up) | 4 | 0 |

   So the harness's 0.15 s sits on the edge of the PROM's decision time (about 0.1 to 0.2 s after the key, in guest time),
   and the outcome moves with how fast the guest runs, which is host load. The mechanism inside the PROM (it samples whether the key
   is still down, or sees the release before it arms the countdown) is not established: only the table above is observed. The
   release timing a real keyboard gives the PROM was not examined; the model's USB keyboard is stock QEMU `usb-kbd` on the PIIX4's
   UHCI.
3. **The harness has two more timing failures, both from fixed key delays.** (a) Keys are sent at fixed times (Esc at 30 s). The PROM reads its keyboard
   only some seconds after the diagnostics screen (measured on a quiet host: first key taken between 6.7 s and 7.7 s, `probe/01`).
   Under load the PROM is slower and the Esc is lost: in `orig-newbuild` runs 01, 03 and 04 (host load 484, 347, 522) the loader never started
   (`banners=0`, 18 FAILs); the screens show the diagnostics prompt still up (`screens/orig-load-all-keys-lost.png`) or "Total RAM" shown by the
   later "1" (`screens/orig-load-esc-lost-ram-info.png`). (b) The loader holds its screen for 5 s and the harness takes one screendump a second after
   COM2 shows "returning to the PROM"; on a slow guest or a busy QMP socket that dump lands outside the hold, or during the second launch, and both crops fail while COM2 passes: the
   audit's signature. Reproduced without extra host load by running a guest about twice as slow (one instruction per translation block,
   `scripts/qemu-slow.sh`): unmodified `boot-check` failed 3 of 5 (`slow-orig`; the screen at capture is the Welcome menu), and a forced
   straight-boot tap failed 2 of 4 (`forced-tap-slow`).
4. **Verdict: harness (Esc tap plus fixed delays) against PROM behaviour; the model is not at fault.** The PROM's menu-or-autoboot choice is
   firmware behaviour; the harness assumed it was deterministic. Nothing in the model was changed, so there is no failing-first model test.

## Reproduction rate

Unmodified `boot-check` (the audit's exact check), one run at a time, load recorded per run in the summaries:

| Build | Runs | Clean | Loader ran twice and check passed | Check failed |
|---|---|---|---|---|
| audit binary (`visws540-guests` `build-fast`, `f3602e93736`), instrumented copy `boot-check-trace` (same keys and checks) | 12 (load 125 to 180) | 11 | 1 | 0 |
| current integration tip `56b3ac5b126`, `build-fast`, unmodified | 12 (load 150 to 520) | 7 | 2 | 3 (loader never started, load 347 to 522) |
| the same tip, guest about 2x slower (`slow-orig`) | 5 | 0 | 2 | 3 (crops fail, COM2 passes) |

The audit's exact failure (ran twice and crops blank) did not occur on the audit's binary at load 125 to 180 (one double launch, check passed). A double launch whose
crops fail needs the second launch to still be starting when the harness takes its dump; I got that signature on the slow guest only, so the rate depends on host speed:
about 1 double launch in 12 to 6 at ordinary load here, and with the audit's load (not recorded) about 1 failure in 2 is plausible but not measured. I did not capture it with the original
harness at the audit's load.

## Fix: patch to shoji's boot-check

`boot-check-hold-esc.patch` (applies with `patch -p1` at shoji's root to `vixnt/loader/boot-check`, `m4.py`, `m5.py`; checked
with `--dry-run` on `origin/main` `8568b571`, whose three files equal `f77fb950`'s). It makes the keys state-driven:

- waits for the blue diagnostics screen, then holds Esc (re-pressing every 5 s if the PROM has not taken it) until the Welcome menu's
  "Start System" label is drawn, then releases; waits for the Boot Selections dialog after "1" before Enter. All in `m4.press_boot_keys`,
  which `--m3`, `--m4` and `--m5` call too (they have the same 0.15 s tap and fixed delays; only the self-test path was run here).
- takes the loader screendump by polling during the loader's 5 s hold instead of once after 1 s.
- adds a check that COM2 shows the loader's banner exactly once.

Results with the patch (current tip): 12 of 12 passed in 15 to 37 s each (`fixed-final`, load 130 to 200), against 55 s with fixed delays;
6 of 6 on the 2x slower guest (`slow-fixed`; run 01 used the first revision of the patch, before the polling change). `--m3` and `--m4`
were not run (no Windows disk here). The unpatched check at the same slow guest: 3 of 5 failed.

## What I could not verify

- Why the PROM picks autoboot or the menu from the key state (no firmware trace was taken; the USB packet trace has no timestamps).
- Whether real hardware behaves the same for a 0.15 s tap.
- The audit's exact failing run on the audit's own host load; the loader build was the `f77fb950`-era one only in behaviour (I used the
  milestone 4 evidence build of `loader.exe`, `7ffcef17...`, which has `/selftest`; its console behaviour at the 5 s hold is the same code).
- The patch in the `--m3` to `--m5` paths.

## Commands

Build (QEMU `sgi-origami-visws-integration` tip `56b3ac5b126`, worktree `visws-boot-flake`, `build-fast`, -O2, no debug_tcg):

    <run-tool> build qemu --src <qemu-worktree> --targets i386-softmmu

(the audit used `visws540-guests` `build-fast` at `f3602e93736`, a different, older build; I ran both). Flash: the PROM with the console on graphics and this boot entry.

    w2k-disk,LoadIdentifier=vixnt loader,SystemPartition=scsi(0)disk(0)rdisk(0)partition(1),OSLoadPartition=scsi(0)disk(0)rdisk(0)partition(1),OSLoader=\os\vixnt\loader.exe,OSLoadFilename=\VIXNT,OSLoadOptions=/fastdetect /selftest

(`prom1005.bin` and `loader.exe` are not archived here: the PROM is SGI's, the loader is in `visws-vixnt-loader-m4-20261127`.) A series, one run at a time:

    IN=<dir with flash.bin and loader.exe> RUNS=<out> scripts/series.sh LABEL QEMU SCRIPT FROM TO
    IN=... RUNS=... scripts/keyseries.sh LABEL QEMU VARIANT FROM TO [keyexp.py args]   # variants: both, base, gap-S, up-S, down-only, probe
    QEMU_REAL=<qemu> scripts/qemu-slow.sh ...   # as QEMU: a guest about 2x slower

`scripts/boot-check` is shoji's, unmodified (`origin/main`); `boot-check-trace` adds a screen/COM2/QMP-event timeline and `-d cpu_reset`;
`boot-check-forced-tap` sends Esc down and up in one QMP call (the straight-boot side of the race, forced); `fixed/` is the patched set.
Each run directory under `runs/` has `timeline.txt` (where there was one), `result.txt`, `com2.log` and `cpu-reset-count.txt`; each series has `summary.txt`
(one line per run: exit code, seconds, load average before and after, loader banners on COM2, FAIL lines). `key-down-only/01` is an invalid
run (a script bug, rc=1, fixed before run 02). Screens: `screens/` (a few PROM screendumps; no images or binaries).

Scratch (runs, build log) and the QEMU worktree were local, not kept (the worktree was on branch `sgi-origami-visws-boot-flake`, reset to the integration tip, no commits).
