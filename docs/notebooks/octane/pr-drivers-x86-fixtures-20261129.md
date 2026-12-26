# drivers-x86 fixtures proof, 2026-11-29

Revision: origin/main 2f846fa924d0e642e622ccaebca67f44f793d3dd. Nothing boots.

- `tools/build -w <scratch> drivers-x86`: exit 0, "all steps ok". Inside the build container it runs
  `test_check_image_x86.py` first: "Ran 9 tests ... OK (skipped=1)". fixsys.sys and fixdll.dll
  sections show 13 and 12 `ok` check-image-x86 lines; the ddk40x name check printed
  `skipped: kits missing (DDK name check)` for both. Log: pr-drivers-x86-fixtures-build-20261129.txt.
- `python3 -I tools/toolchain/test_check_image_x86.py` run directly on the host: exit 1, 9 of 9
  FAILED, `FileNotFoundError: 'llvm-dlltool'` (the host has no clang, lld-link or llvm-dlltool;
  nothing is installed on the host by rule). Log: pr-drivers-x86-fixtures-host-unittest-20261129.txt.
  The build script runs this same test in the container, where it passes.
