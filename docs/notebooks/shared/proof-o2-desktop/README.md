# o2-desktop proof, 2026-11-29

Result: not run, blocked. The o2-desktops-on-setup-disk change is not on `origin/main`
(3386d05f): `tools/bootcheck/boot` still lists only `origin200-setup`, `origin2000-setup`,
`origin2000-mp2-setup`, `o2-setup`, `indy-setup`, `origin350-prom-stage` and `origin300-switch`
as checks that need no `INSTALLED`, and no remote branch or commit subject mentions it.

With `INSTALLED` unset the check stops before any boot (WORK, BUILD and NT_KITS set to dummies):

    tools/bootcheck/boot: line 115: INSTALLED: parameter null or not set    (exit 1)

So there is no boot log and there are no screendumps: the logon dialog, desktop and proof
crops and the crime.dll display driver were not examined. A queued `tools/bootslot/bootslot`
run with INSTALLED unset waited about 15 minutes for a slot on a host at load average 260-410
and was stopped before it printed anything, so its own outcome was not observed; the guard
line above was read by running the script directly.

The check needs the setup disk `o2-setup` keeps, wired in as the default disk for `o2-desktop`,
before this proof can pass or fail on the desktop itself.
