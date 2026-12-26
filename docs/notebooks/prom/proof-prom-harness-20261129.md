# ip27prom differential harness check, 2026-11-29

Command: `tools/bootslot/bootslot tools/build -w <scratch> check` with `IP27PROM_PAYLOAD` set to the
stock image's unpacked payload (`firmware/6.5.30/ip27prom.payload.bin`, sha256 c2c69bf3...437fdd; it
exists in the golden asset root, so the payload was not the blocker). One run, no timeout.
Built on ca816c9c; `origin/main` had moved to 0cedd481 by the time the run ended, and
`tools/ip27prom-diff` is unchanged between the two.

Result: fail. The `ip27prom` step stops before any scenario runs:

    ERROR: setUpClass (test_harness.PayloadTests)
      File "/src/tools/ip27prom-diff/test_harness.py", line 246, in setUpClass
        import scenarios
      File "/src/tools/ip27prom-diff/scenarios.py", line 1462
        0x436C)
    IndentationError: unexpected indent

`scenarios.py` line 1461 already closes a tuple with `0x3FF8)`, and the next lines carry stray
continuations: `0x436C)` (blame: 3be632f9) and `0x4494)` (54064cfa), then a third line ending
`0x47A8)`. Both commits landed on 2026-11-28. `ast.parse` of the file on current
`origin/main` fails the same way. Every other check step passed (io6prom, ip30prom, ip35prom,
ip24prom, hals-x86, loader-x86, drivers-x86).

Scenario files az to bf are also absent on `origin/main`: `tools/ip27prom-diff` ends at
`scenarios_ay.py`. They exist only on unlanded branches (`pk_az` to `pk_bf`,
`land-pk_*`). Nothing was compared against the stock capture, so no scenario reports
identical or pass.

The log excerpt is `proof-prom-harness-check-20261129.txt`. No guest booted, so there are no
screendumps.
