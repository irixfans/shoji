# One file per work package, one line per deliberate difference from SGI's run. Concatenate them for
# `promtrace.py --allow`. Code ranges are flash offsets, memory ranges physical addresses.

# ramown LO HI reason               stores through sp by code in [LO, HI) are not compared (frames.txt: the whole PROM)
# ramloc PCLO PCHI ALO AHI reason   stores by that code into the window compare by width and value, not address
# ramstk PCLO PCHI ALO AHI reason   such stores are not compared
# ram LO HI reason                  stores to those addresses are not compared (use ramloc or ramstk for a frame)
# ramfn LO HI reason                stores by that code are not compared (a stored time)
# reqval PA PCLO PCHI reason        the value of that write is not compared
# conmask REGEX REASON              in both consoles, the first group of each line REGEX matches becomes <n> before
#                                   the consoles compare (REGEX has no spaces; write \s); the same bytes sent as requests are untouched
