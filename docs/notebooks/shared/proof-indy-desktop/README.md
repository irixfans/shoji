# indy-desktop proof: not run, pkgA not on main

Checked 2026-11-29 against origin/main 7bfa0b5f.

The check needs the Setup-disk reuse tooling (`tools/ntsetup refresh`, `setup_disk` in
`tools/bootcheck/boot`, `refresh.log`). None of it is on main:

- `git cherry origin/main origin/pkgA` lists 761476d8, fece9d87 and af375395 as unmerged.
- `git grep -n setup_disk origin/main -- tools` and `git grep -n refresh.log origin/main -- tools` find nothing.
- `git branch -r --contains 761476d8` shows only `origin/pkgA`.

On main, `tools/bootcheck/boot indy-desktop` still requires `INSTALLED` (a Jazz-made image) and
never reads an indy-setup disk, so a run there would not test the expected behaviour. No boot
was started, so there is no boot log or screendump.
