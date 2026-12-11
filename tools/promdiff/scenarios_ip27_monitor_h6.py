"""Seeded scenarios for the command line parser of the CPU PROM (0x34520), a table-driven parser whose tables stay SGI's data. The scanner (0x33600) is a stub that
hands out a scripted token list, so each scenario is one line: CHAINS holds, for each rule that has an action, the shortest token chain that reduces it (found by
running the parser's tables), and the random lines draw tokens the grammar shifts. The lookup callees of the action cases answer from short scripts."""
import random
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw06 import run_index

# the token kinds some state of the grammar shifts
TERMS = [
    33, 36, 37, 38, 40, 41, 42, 43, 45, 47, 58, 59, 60, 61, 62, 63, 94, 123, 124, 125, 126, 257, 258, 259, 260, 261, 262, 263, 264, 265, 266, 267,
    268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296,
    297, 298, 299, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 322, 323, 324, 325,
    326, 327, 328, 329, 330, 331, 332, 333, 334, 335, 336, 337, 338, 339, 340, 341, 342, 343, 344, 345, 346, 347, 348, 349, 350, 351, 352, 353, 354,
    355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 380, 381, 382, 383,
    384, 385, 386, 387, 388, 389, 390, 391, 392, 393, 394, 395, 396, 397, 398, 399, 400, 401, 402, 403, 406, 407, 408, 409, 410, 411, 412, 413, 414,
    415, 416, 417, 418, 419, 420, 421, 422, 423, 424, 425, 427, 428, 429,
]

# a token chain per rule with an action, the line's end (0) implied
CHAINS = [
    "279 427", "357 427 427", "36 428", "281 427", "283 427", "280", "286", "425", "36 429", "63 257", "287 428", "358 427", "359 427", "392 427",
    "257 33 427", "276 427 427", "59", "63", "261", "262", "290", "293", "294", "295", "296", "297", "298", "299", "300", "301", "314", "315", "316",
    "327", "328", "329", "330", "331", "332", "333", "334", "336", "337", "338", "339", "340", "342", "343", "344", "347", "348", "349", "350",
    "351", "352", "353", "355", "356", "360", "361", "362", "363", "364", "365", "366", "367", "368", "369", "372", "373", "379", "380", "381",
    "382", "383", "384", "385", "386", "387", "388", "391", "392", "393", "394", "395", "396", "397", "398", "123 125", "258 427", "259 427",
    "260 427", "261 427", "261 428", "261 429", "262 427", "263 427", "264 427", "265 427", "266 427", "267 427", "268 427", "269 427", "270 427",
    "271 427", "272 427", "284 427", "285 427", "287 429", "288 427", "289 427", "293 257", "295 428", "297 427", "298 427", "299 427", "300 427",
    "301 427", "302 427", "303 427", "304 427", "305 427", "306 427", "307 427", "308 427", "309 427", "310 427", "313 428", "317 428", "326 427",
    "328 427", "329 428", "335 427", "340 428", "341 427", "344 428", "345 427", "346 427", "349 428", "351 427", "352 427", "353 428", "354 427",
    "361 427", "363 428", "364 427", "365 427", "368 427", "369 427", "370 427", "378 427", "379 427", "380 427", "381 427", "382 427", "389 428",
    "390 428", "391 428", "393 428", "394 428", "395 428", "396 428", "397 428", "398 428", "399 427", "36 410 427", "36 411 427", "36 412 427",
    "36 413 427", "36 414 427", "36 415 427", "36 416 427", "36 417 427", "36 421 427", "36 422 427", "36 424 427", "257 42 427", "257 43 427",
    "257 45 427", "257 126 427", "257 264 427", "257 265 427", "257 266 427", "257 267 427", "261 428 126", "261 428 427", "263 427 427",
    "264 427 427", "265 427 427", "266 427 427", "267 427 427", "268 427 427", "269 427 427", "270 427 427", "271 427 427", "272 427 427",
    "273 427 427", "274 428 427", "274 429 427", "275 427 427", "276 427 428", "282 40 59", "287 428 428", "288 427 427", "289 427 427",
    "291 418 427", "292 418 427", "318 428 427", "319 418 427", "320 418 427", "321 418 427", "322 427 427", "323 427 427", "324 427 427",
    "325 427 427", "329 428 427", "331 427 427", "340 418 427", "341 427 427", "342 418 427", "343 418 427", "345 427 427", "346 427 427",
    "348 427 427", "354 427 427", "355 418 427", "356 427 427", "360 418 427", "362 418 427", "367 418 427", "377 427 427", "378 427 427",
    "379 427 427", "385 418 427", "387 418 427", "389 428 428", "391 418 427", "392 418 427", "392 427 427", "393 428 428", "394 428 428",
    "395 428 428", "396 428 428", "397 428 428", "398 428 428", "428 61 427", "429 61 427", "36 40 427 41", "36 418 427 427", "36 419 427 427",
    "36 420 427 427", "36 423 427 427", "257 427 37 427", "257 427 38 427", "257 427 42 427", "257 427 43 427", "257 427 45 427", "257 427 47 427",
    "257 427 60 427", "257 427 62 427", "257 427 94 427", "257 427 124 427", "257 427 400 427", "257 427 401 427", "257 427 402 427",
    "257 427 403 427", "257 427 406 427", "257 427 407 427", "257 427 408 427", "257 427 409 427", "261 418 427 428", "269 427 427 427",
    "270 427 427 427", "271 427 427 427", "272 427 427 427", "277 427 427 427", "278 427 427 427", "287 428 428 428", "288 427 427 427",
    "289 427 427 427", "292 418 427 428", "311 427 427 427", "312 427 427 427", "317 428 418 427", "319 418 427 428", "320 418 427 428",
    "321 418 427 428", "340 418 427 428", "345 427 427 427", "353 418 427 428", "373 418 427 428", "374 427 427 427", "375 427 427 427",
    "376 427 427 427", "379 427 427 427", "389 418 427 428", "390 418 427 428", "391 418 427 428", "392 418 427 427", "394 428 428 428",
    "395 428 428 428", "396 428 428 428", "397 428 428 428", "398 428 428 428", "410 427 61 427", "428 60 427 62",
]

CTX = FZ + 0x400
SCAN = FZ + 0x100
TABLE_ENTRY = FZ + 0x900     # what a lookup answers: an entry whose word at +8 is read
SYMBOL = FZ + 0xA00          # what the record finder answers: a pointer to a pointer


def be64(v):
    return struct.pack(">Q", v & M64)


def feed(tokens, value=None):
    """The scanner: one token kind per call, then 0 (the line's end) for ever. The value words are made from the position so both runs see the same ones."""
    st = [None, 0]

    def scan(m, a):
        i = run_index(m, st)
        kind = tokens[i] if i < len(tokens) else 0
        v = (0x1000 + 0x111 * i) if value is None or kind == 0 else value
        m.model.write(a[0], be64(v) + be64(kind) + be64(i) + be64(0x5A5A))
        return kind
    return scan


def script(vals):
    """A callee that answers `vals` in order, then the last one, in each run."""
    st = [None, 0]
    return lambda m, a: vals[min(run_index(m, st), len(vals) - 1)] & M64


# SGI's tables name no error recovery, so a few scenarios patch one in: state 0 shifts the error token (0x100) to state 2, whose check word then says so
TABLES = 0x74CC8
RECOVER = [(TABLES + 0x57660 + 4 * (1130 + 0x100), be64(2)[4:]), (TABLES + 0x5AB30 + 4 * 2, be64(0x100)[4:])]


def run(tag, tokens, lookup=(TABLE_ENTRY,), find=(3,), reg=(5,), sym=0, value=None, note="", a4=False, patch=None):
    def put_sym(m, a):
        m.model.write(a[0] + 8, be64(0x7777))
        return sym
    fuzz("ip27_monitor_h6.fn_34520.parse_command_line." + tag, 0x34520, 1, lambda r: (SCAN, CTX, 0),
         {0x33600: ("call", 2, feed(tokens, value)), 0x335D4: (3, "z"), 0x34440: (3, "z"), 0x333A4: ("call", 4, script(lookup)), 0x334F0: ("call", 1, script(find)),
          0x33240: ("call", 3, script(reg)), 0x3313C: ("call", 1, lambda m, a: SYMBOL), 0x33198: (2, "z"), 0x4CF50: (2, "z"), 0x581B4: (4 if a4 else 5, "z"),
          0x36E8C: ("call", 1, put_sym)},
         init=lambda r, a: [(TABLE_ENTRY + 8, be64(0x1234)), (SYMBOL, be64(FZ + 0xB00)), (FZ + 0xB00, b"name\0"), (CTX + 0x420, bytes(4))], ret_bits=64,
         out=[(CTX, 0x430)], patch=patch, note=note or "a line of scripted tokens through the parser's tables")


for k, chain in enumerate(CHAINS):
    run("rule_chain%d" % k, [int(t) for t in chain.split()], note="the shortest chain that reduces a rule: its action case appends its token")

# the action cases that look names up, with the answers that take each branch
HAND = {13: (261, 428, 427), 14: (261, 428, 126), 15: (261, 428), 16: (261, 418, 427, 428), 46: (274, 428, 427), 53: (428, 61, 427), 289: (36, 428)}
LOOKUPS = ((0,), (TABLE_ENTRY,), (0, TABLE_ENTRY), (0, 0, TABLE_ENTRY), (0, 0, 0, TABLE_ENTRY))
for rule, toks in HAND.items():
    for i, lk in enumerate(LOOKUPS):
        for fnd in (-1, 3):
            if rule in (46, 53) and i:
                continue
            run("rule%d_lookup%d_find%d" % (rule, i, fnd), list(toks), lookup=lk, find=(fnd,), sym=(-1, 0)[i & 1],
                note="the lookup callees answer none, some, or only a later table; the name finder a position or none")
for reg in (-1, 5):
    run("rule308_reg%d" % reg, [276, 427, 428], reg=(reg,), note="the register offset lookup fails or answers")
run("rule54_zero", [279, 427], value=0, note="a zero operand is an error")
run("rule54_nonzero", [279, 427], value=7)
for r in (337, 338, 340, 341, 342):
    toks = {337: (287, 428), 338: (287, 429), 340: (428, 60, 427, 62), 341: (428,), 342: (63, 257)}[r]
    run("rule%d" % r, list(toks), a4=(r == 340), note="the action case that calls a formatter or the string pusher")

# a long line overflows the stack; random lines end in syntax errors at other states (the grammar has no error recovery, so those pop the stack empty)
run("overflow", [279, 428, 281, 429, 370, 266, 424, 416, 420, 419, 427, 419, 420, 424, 423, 40, 428, 60], note="a line that shifts until the 21st state does not fit")
rng = random.Random("ip27_monitor_h6.random")
for k in range(48):
    n = rng.choice((2, 3, 4, 5, 6, 8, 12))
    run("random%d" % k, [rng.choice(TERMS) for _ in range(n)], note="random tokens: syntax errors, recovery pops and discards")

for k, toks in enumerate(([263, 268], [320, 425], [422, 425, 358])):
    run("recover%d" % k, toks, patch=lambda r, a: RECOVER, note="an error pops to state 0 and shifts the error token; tokens are discarded until one shifts; the end of the line stops it")
for k in range(24):
    run("recover_random%d" % k, [rng.choice(TERMS) for _ in range(rng.choice((2, 3, 4, 5, 6)))], patch=lambda r, a: RECOVER, note="random tokens with error recovery in the tables")

run("scan_negative_first", [M64], note="a scanner answer below zero reads as the end of the line")
run("scan_negative_exception", [425, M64], note="the same where the exception table is consulted")
