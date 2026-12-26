# tezro-two-pic-desktop: not runnable on main (2026-11-29)

Result: FAIL (precondition). The check does not exist on origin/main `7bfa0b5f`, so no
boot ran and there is no boot log or screendump.

Command, from a worktree at that revision:

    EXPECT_SECS=4000 tools/bootslot/bootslot tools/bootcheck/boot tezro-two-pic-desktop

Output, exit 1:

    tools/bootcheck/boot: line 114: WORK: parameter null or not set

That line is the launcher's environment guard, not a verdict on the check. The
environment was left unset on purpose: `boot` has no `tezro-two-pic-desktop` case
and `tools/bootcheck/checks/` has no such file, so supplying one would not have
started the stage either.

Evidence the check is absent:

- `git ls-tree -r origin/main` lists `tools/bootcheck/checks/tezro-prom-desktop.toml`
  and no file with `two-pic` in its name; `tools/bootcheck/boot` mentions only the
  one-processor `tezro-prom-desktop` (`topology=tezro-one-processor`).
- No local or remote branch carries a `two-pic` check file. `origin/pic2`
  (`4956bd25`) is 5 commits ahead of main and not merged; it holds the second-PIC
  HAL and devarc work (`ip35/hal: take a second PIC's two heads as PCI buses 2
  and 3`, `devarc/ip53: bring up a Tezro's second PIC at widget 11 when it
  answers`) but no check.

Needed before this can run: the second-PIC branch landed on main, and a
`tezro-two-pic-desktop` check file plus its `boot` case (QEMU
`topology=tezro-ip53`, second PIC at widget 11, proof markers for PIC heads 2
and 3 little-endian and the HAL banner naming both PICs).

Not run: the second attempt, since the failure is not a timeout.
