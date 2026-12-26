# o2-setup proof, 2026-11-29

Result: not run, blocked. The O2 display entry (`land-C`, 7b7ddd08) is not on
`origin/main` (b41e6484), so the expected result cannot be met there and a boot would prove nothing
about it. No boot log and no screendumps exist.

What `origin/main` has, read from the tree:

- `ip32/setup/winnt.sif` and `ip32/setup/txtsetup.oem` mention `crime` zero times.
- `tools/bootcheck/boot` calls `ntsetup/checkdisplay` only for `origin200-setup` (name `rad4`, line 208) and
  the Indy's check (name `newport`, line 364). The `o2-setup` branch of the script (line 212 on) never calls it.
- `git merge-base --is-ancestor 7b7ddd08 origin/main` fails; `land-C` is one commit (7bfa0b5f plus
  7b7ddd08) 23 commits behind main. It adds the OEM entry, the `checkdisplay ... crime` call and
  a saved log and three screens of its own run (`o2-setup-crime-oem-*.boot.txt`, `.png`).
- The change `ip32/setup: install crime.dll for the O2's installed system` is not merged.

Also missing for a run on this host today: no `BUILD` directory (`stage-build` not run), and the only O2 QEMU
binary found is `o2-2416/build-fast` (built 2026-11-26 17:06 from 7c422cb2fc8); the O2 integration worktree
`o2-integ-20261129` has no build directory and is not mine to build in. Host load average was 132, 208, 248.

To prove it: land that change (or run on a merge of main and 7b7ddd08), build the current O2 branches with the R5000
module, then `tools/bootslot/bootslot tools/bootcheck/boot o2-setup` and
`tools/ntsetup/checkdisplay <kept disk.raw> crime` in the toolchain image.
