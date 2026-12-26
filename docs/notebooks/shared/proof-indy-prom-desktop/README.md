# indy-prom-desktop proof: not run, pkgA not on main

Checked 2026-11-29 against origin/main b41e6484.

The check is meant to boot the kept indy-setup disk, not a Jazz-made install. That needs the
Setup-disk reuse tooling (`tools/ntsetup refresh`, `setup_disk` in `tools/bootcheck/boot`).
None of it is on main:

- `git cherry origin/main origin/pkgA` lists 761476d8, fece9d87 and af375395 as unmerged.
- `git grep -n setup_disk origin/main -- tools` and `git grep -n refresh.log origin/main -- tools` find nothing.
- `tools/bootcheck/boot` on main line 118 still exempts only the Setup checks from
  `INSTALLED`, so `indy-prom-desktop` demands a Jazz-made raw image and never reads the
  indy-setup disk.

A run on main would boot an INSTALLED image, which the expected result excludes, so no
boot was started and there is no boot log or screendump. Result: not run (the
prerequisite landing has not happened), neither pass nor fail.
