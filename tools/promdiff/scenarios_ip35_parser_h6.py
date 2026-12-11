"""Seeded scenarios for the command line parser of the CPU PROM (0x3ee40), a table-driven parser whose tables stay SGI's data. The scanner (0x3ded4) is a stub that
hands out a scripted token list, so each scenario is one line: CHAINS holds, for each rule that has an action, the shortest token chain that reduces it (found by
running the parser's tables), and the random lines draw tokens the grammar shifts. The lookup callees of the action cases answer from short scripts."""
import random
import struct

from harness import M64, STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, RAM, dword

# the token kinds some state of the grammar shifts
TERMS = [33, 36, 37, 38, 40, 41, 42, 43, 44, 45, 47, 58, 59, 60, 61, 62, 63, 91, 93, 94, 123, 124, 125, 126, 257, 258, 259, 260, 261, 262, 263, 264, 265, 266, 267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 322, 323, 324, 325, 326, 327, 328, 329, 330, 331, 332, 333, 334, 335, 336, 337, 338, 339, 340, 341, 342, 343, 344, 345, 346, 347, 348, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 392, 393, 394, 395, 396, 397, 398, 399, 400, 401, 402, 403, 404, 405, 406, 407, 408, 409, 410, 411, 412, 413, 414, 415, 418, 419, 420, 421, 422, 423, 424, 425, 426, 427, 428, 429, 430, 431, 432, 433, 434, 435, 436, 437, 438, 440, 441, 442]

# a token chain per rule with an action, the line's end (0) implied
CHAINS = [
    "438",
    "261",
    "262",
    "280",
    "281",
    "283",
    "286",
    "290",
    "293",
    "63",
    "294",
    "295",
    "296",
    "297",
    "298",
    "299",
    "300",
    "301",
    "316",
    "320",
    "317",
    "318",
    "319",
    "322",
    "323",
    "324",
    "336",
    "337",
    "338",
    "339",
    "340",
    "341",
    "342",
    "343",
    "346",
    "347",
    "348",
    "344",
    "349",
    "350",
    "352",
    "353",
    "366",
    "367",
    "368",
    "375",
    "369",
    "370",
    "371",
    "354",
    "358",
    "359",
    "360",
    "361",
    "362",
    "357",
    "363",
    "365",
    "372",
    "373",
    "374",
    "383",
    "376",
    "377",
    "395",
    "378",
    "379",
    "382",
    "389",
    "390",
    "391",
    "392",
    "393",
    "394",
    "396",
    "397",
    "398",
    "399",
    "402",
    "403",
    "313",
    "314",
    "315",
    "404",
    "408",
    "409",
    "405",
    "406",
    "407",
    "410",
    "442",
    "441",
    "257 440",
    "258 440",
    "259 440",
    "260 440",
    "261 442",
    "261 440",
    "261 441",
    "262 440",
    "263 440",
    "264 440",
    "265 440",
    "266 440",
    "267 440",
    "268 440",
    "269 440",
    "270 440",
    "271 440",
    "272 440",
    "279 440",
    "281 440",
    "283 440",
    "284 440",
    "285 440",
    "287 441",
    "288 440",
    "289 440",
    "290 441",
    "293 257",
    "63 257",
    "295 441",
    "297 440",
    "298 440",
    "299 440",
    "300 440",
    "301 440",
    "302 440",
    "303 440",
    "304 440",
    "305 440",
    "306 440",
    "307 440",
    "308 440",
    "309 440",
    "310 440",
    "321 441",
    "325 441",
    "327 440",
    "335 440",
    "337 440",
    "338 441",
    "345 440",
    "350 441",
    "351 440",
    "367 440",
    "368 440",
    "375 440",
    "370 440",
    "354 441",
    "355 440",
    "356 440",
    "359 441",
    "361 440",
    "362 440",
    "363 441",
    "364 440",
    "372 441",
    "373 440",
    "374 440",
    "378 440",
    "379 440",
    "380 440",
    "388 440",
    "389 440",
    "391 440",
    "392 440",
    "393 440",
    "400 441",
    "401 441",
    "402 441",
    "403 440",
    "411 440",
    "404 441",
    "408 441",
    "409 441",
    "405 441",
    "406 441",
    "407 441",
    "410 441",
    "36 442",
    "36 441",
    "287 442",
    "261 441 440",
    "261 441 126",
    "263 440 440",
    "264 440 440",
    "265 440 440",
    "266 440 440",
    "267 440 440",
    "268 440 440",
    "269 440 440",
    "270 440 440",
    "271 440 440",
    "272 440 440",
    "273 440 440",
    "274 442 440",
    "274 441 440",
    "275 440 440",
    "276 440 440",
    "442 61 440",
    "441 61 440",
    "282 40 59",
    "287 441 441",
    "288 440 440",
    "289 440 440",
    "291 430 440",
    "292 430 440",
    "326 441 440",
    "329 430 440",
    "328 430 440",
    "330 430 440",
    "331 440 440",
    "332 440 440",
    "333 440 440",
    "334 440 440",
    "338 441 440",
    "340 440 440",
    "350 430 440",
    "351 440 440",
    "352 430 440",
    "353 430 440",
    "366 440 440",
    "369 430 440",
    "371 430 440",
    "355 440 440",
    "356 440 440",
    "358 440 440",
    "364 440 440",
    "365 430 440",
    "377 430 440",
    "387 440 440",
    "388 440 440",
    "389 440 440",
    "396 430 440",
    "398 430 440",
    "400 441 441",
    "402 430 440",
    "403 430 440",
    "403 440 440",
    "404 441 441",
    "408 441 441",
    "409 441 441",
    "405 441 441",
    "406 441 441",
    "407 441 441",
    "36 422 440",
    "36 423 440",
    "36 424 440",
    "36 425 440",
    "36 426 440",
    "36 427 440",
    "36 428 440",
    "36 429 440",
    "36 433 440",
    "36 434 440",
    "36 436 440",
    "276 440 441",
    "257 126 440",
    "257 42 440",
    "257 267 440",
    "257 266 440",
    "257 265 440",
    "257 264 440",
    "257 33 440",
    "257 45 440",
    "261 430 440 441",
    "261 437 440 441",
    "269 440 440 440",
    "270 440 440 440",
    "271 440 440 440",
    "272 440 440 440",
    "277 440 440 440",
    "278 440 440 440",
    "422 440 61 440",
    "287 441 441 441",
    "288 440 440 440",
    "289 440 440 440",
    "292 430 440 441",
    "311 440 440 440",
    "312 440 440 440",
    "325 441 430 440",
    "329 430 440 441",
    "328 430 440 441",
    "330 430 440 441",
    "350 430 440 441",
    "355 440 440 440",
    "363 430 440 441",
    "383 430 440 441",
    "384 440 440 440",
    "385 440 440 440",
    "386 440 440 440",
    "389 440 440 440",
    "390 430 440 441",
    "400 430 440 441",
    "401 430 440 441",
    "402 430 440 441",
    "403 430 440 440",
    "408 441 441 441",
    "409 441 441 441",
    "405 441 441 441",
    "406 441 441 441",
    "407 441 441 441",
    "36 430 440 440",
    "36 431 440 440",
    "36 432 440 440",
    "36 435 440 440",
    "36 437 440 440",
    "257 440 43 440",
    "257 440 45 440",
    "257 440 42 440",
    "257 440 47 440",
    "257 440 37 440",
    "257 440 124 440",
    "257 440 38 440",
    "257 440 94 440",
    "257 440 414 440",
    "257 440 415 440",
    "257 440 418 440",
    "257 440 419 440",
    "257 440 60 440",
    "257 440 62 440",
    "257 440 420 440",
    "257 440 421 440",
    "257 440 413 440",
    "257 440 412 440",
    "441 60 440 62",
    "282 40 59 440 59",
    "289 440 440 440 440",
    "312 440 440 440 440",
    "400 430 440 441 441",
    "403 430 440 440 440",
    "408 441 441 441 441",
    "409 441 441 441 441",
    "407 441 441 441 441",
    "36 91 441 61 440",
    "261 430 440 437 440 441",
    "261 437 440 430 440 441",
    "282 40 59 440 59 41",
    "289 440 440 440 440 440",
    "441 60 440 58 440 62",
    "36 91 441 61 440 44 441 61 440",
]

# gp slots the parser reads; each holds a distinct value so a logged token names its slot
SLOTS = [-32712, -32424, -30376, -30368, -30352, -30344, -30320, -30312, -30304, -30296, -30288, -30280, -30272, -30264, -30256, -30248, -30240, -30232, -30224, -30216, -30208, -30200, -30192, -30184, -30176, -30168, -30160, -30152, -30144, -30136, -30128, -30120, -30112, -30104, -30096, -30088, -30080, -30072, -30064, -30056, -30048, -30040, -30032, -30024, -30016, -30008, -30000, -29992, -29984, -29976, -29968, -29960, -29952, -29944, -29936, -29928, -29920, -29912, -29904, -29896, -29888, -29880, -29872, -29864, -29856, -29848, -29840, -29832, -29824, -29816, -29808, -29800, -29792, -29784, -29776, -29768, -29760, -29752, -29744, -29736, -29728, -29720, -29712, -29704, -29696, -29688, -29680, -29672, -29664, -29656, -29648, -29640, -29632, -29624, -29616, -29608, -29600, -29592, -29584, -29576, -29568, -29560, -29552, -29544, -29536, -29528, -29520, -29512, -29504, -29496, -29488, -29480, -29472, -29464, -29456, -29448, -29440, -29432, -29424, -29416, -29408, -29400, -29392, -29384, -29376, -29368, -29360, -29352, -29344, -29336, -29328, -29320, -29312, -29304, -29296, -29288, -29280, -29272, -29264, -29256, -29248, -29240, -29232, -29224, -29216, -29208, -29200, -29192, -29184, -29176, -29168, -29160, -29152, -29144, -29136, -29128, -29120, -29112, -29104, -29096, -29088, -29080, -29072, -29064]
WINDOW = 0xC000_0000_1FC0_0000
# -30328 is SGI's jump table of action cases, which the stock run reads and the rebuild does not
SPECIAL = {-30352: WINDOW + 0x8A958, -30368: WINDOW + 0x132958, -30376: WINDOW + 0x6EFA8, -30328: WINDOW + 0x6D4E8}

SCAN = BUF + 0x100
CTX = BUF + 0x400
TABLE_ENTRY = BUF + 0xA000     # what a lookup answers: an entry whose word at +8 is read
SYMBOL = BUF + 0xA100          # what the record finder answers: a pointer to a pointer
TABLES = 0x13A958              # flash offset of the parser's tables
RECOVER = [(TABLES - 0x5B8 + 4 * (1195 + 0x100), struct.pack(">I", 2)), (TABLES + 0x3250 + 4 * 2, struct.pack(">I", 0x100))]


def be64(v):
    return struct.pack(">Q", v & M64)


def frame(m, a):
    """The call's arguments with every pointer into the stack replaced by a mark (the frames differ by design)."""
    return tuple("frame" if STACK_TOP - STACK_SIZE <= x < STACK_TOP else x for x in a)


def once(st, m):
    """The number of this call within the current run: a stub's state is reset when a run starts (each run has its own model)."""
    if st[0] is not m.model:
        st[0], st[1] = m.model, 0
    st[1] += 1
    return st[1] - 1


def script(vals):
    """A callee that answers `vals` in order, then the last one, in each run."""
    st = [None, 0]
    return lambda m, a: vals[min(once(st, m), len(vals) - 1)] & M64


def feed(tokens, value=None):
    """The scanner: one token kind per call, then 0 (the line's end) for ever. The value words are made from the position so both runs see the same ones."""
    st = [None, 0]

    def scan(m, a):
        i = once(st, m)
        kind = tokens[i] if i < len(tokens) else 0
        v = (0x1000 + 0x111 * i) if value is None or kind == 0 else value
        m.model.write(a[0], be64(v) + be64(kind) + be64(i) + be64(0x5A5A))
        return kind
    return scan


def run(tag, tokens, lookup=(TABLE_ENTRY,), find=(3,), reg=(5,), sym=0, value=None, note="", patch=None, ctx16=(0x1111, 0x2222)):
    def put_sym(m, a):
        m.model.write(a[0] + 8, be64(0x7777))
        return sym
    init = [(GP + s, dword(SPECIAL.get(s, 0x5000_0000_0000_0000 | -s))) for s in sorted(set(SLOTS) | set(SPECIAL))]
    init += [(TABLE_ENTRY + 8, be64(0x1234)), (TABLE_ENTRY + 5, b"\x6b"), (SYMBOL, be64(BUF + 0xB00)), (BUF + 0xB00, b"name\0"), (CTX + 16, be64(ctx16[0])), (CTX + 24, be64(ctx16[1]))]
    stubs = {0x3DED4: Stub(ret=feed(tokens, value), args=2, view=frame),
             0x3ED60: Stub(args=3, view=frame), 0x3DEA8: Stub(args=3, view=frame), 0x3D948: Stub(args=2), 0x3D8A0: Stub(args=2, view=frame),
             0x3DC94: Stub(ret=script(lookup), args=4, view=frame), 0x3DDE0: Stub(ret=script(find), args=1, view=frame), 0x3DB30: Stub(ret=script(reg), args=3, view=frame),
             0x3D844: Stub(ret=lambda m, a: SYMBOL, args=1), 0x3D98C: Stub(ret=script(lookup), args=4, view=frame), 0x41C18: Stub(ret=put_sym, args=1, view=frame),
             0x675F4: Stub(args=5, view=frame), 0x675C8: Stub(args=2, view=frame)}
    ALL.append(Scenario(name="ip35_parser_h6.fn_3ee40.parse_command_line." + tag, function=0x3EE40, args=(SCAN, CTX, 0), ram=RAM, regs={"gp": GP}, init=init, stubs=stubs,
                        ret_bits=64, patch=list(patch or ()), note=note or "a line of scripted tokens through the parser's tables"))


for k, chain in enumerate(CHAINS):
    run("rule_chain%d" % k, [int(t) for t in chain.split()], note="the shortest chain that reduces a rule: its action case appends its token")

# the action cases that look names up, with the answers that take each branch
HAND = {13: (261, 441, 440), 14: (261, 441, 126), 15: (261, 441), 16: (261, 430, 440, 441), 17: (261, 437, 440, 441), 18: (261, 430, 440, 437, 440, 441),
        19: (261, 437, 440, 430, 440, 441), 49: (274, 441, 440), 56: (441, 61, 440), 307: (36, 441)}
LOOKUPS = ((0,), (TABLE_ENTRY,), (0, TABLE_ENTRY), (0, 0, TABLE_ENTRY), (0, 0, 0, TABLE_ENTRY), (0, 0, 0, 0, TABLE_ENTRY), (0, 0, 0, 0, 0))
for rule, toks in HAND.items():
    for i, lk in enumerate(LOOKUPS):
        for fnd in (-1, 3):
            for sym in (0, -1) if rule == 307 else (0,):
                run("rule%d_lookup%d_find%d_sym%d" % (rule, i, fnd, sym), list(toks), lookup=lk, find=(fnd,), sym=sym,
                    note="the lookup callees answer none, some, or only a later table; the name finder a position or none")
for reg in (-1, 5):
    run("rule328_reg%d" % reg, [276, 440, 441], reg=(reg,), note="the register offset lookup fails or answers")
run("rule57_zero", [279, 440], value=0, note="a zero operand is an error")
run("rule57_nonzero", [279, 440], value=7)
for k, (ctx16, lk) in enumerate((((0x1111, 0), (TABLE_ENTRY,)), ((0x1111, 0x2222), (0,)), ((0x1111, 0x2222), (TABLE_ENTRY,)))):
    run("rule360_%d" % k, [36, 91, 441, 61, 440], lookup=lk, ctx16=ctx16, note="the table entry finder gets no range, no entry or an entry")

# a line that shifts until the 21st state does not fit
run("overflow", [36] * 24, note="a line that shifts until the 21st state does not fit")


# a long line overflows the stack; random lines end in syntax errors at other states (the grammar has no error recovery, so those pop the stack empty)
rng = random.Random("ip35_parser_h6.random")
for k in range(48):
    n = rng.choice((2, 3, 4, 5, 6, 8, 12))
    run("random%d" % k, [rng.choice(TERMS) for _ in range(n)], note="random tokens: syntax errors, recovery pops and discards")

for k, toks in enumerate(([441, 441], [58, 440], [279, 93])):
    run("recover%d" % k, toks, patch=RECOVER, note="an error pops to state 0 and shifts the error token; tokens are discarded until one shifts; the end of the line stops it")
for k in range(24):
    run("recover_random%d" % k, [rng.choice(TERMS) for _ in range(rng.choice((2, 3, 4, 5, 6)))], patch=RECOVER, note="random tokens with error recovery in the tables")

run("scan_negative_first", [M64], note="a scanner answer below zero reads as the end of the line")
run("scan_negative_exception", [441, M64], note="the same where the exception table is consulted")
