"""Function names: chips' names at or above a confidence become Rust names; the rest stay neutral and are recorded beside the output."""
import keyword
import re

THRESHOLD = 65
RUST_KEYWORDS = {"as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop",
                 "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
                 "unsafe", "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro", "override",
                 "priv", "typeof", "unsized", "virtual", "yield", "try", "gen"}


def neutral(addr):
    return "fn_%08x" % (addr & 0xFFFFFFFF) if addr < 1 << 32 else "fn_%016x" % addr


def ident(name):
    s = re.sub(r"[^0-9A-Za-z_]", "_", name)
    if not s or s[0].isdigit():
        s = "_" + s
    return s if s not in RUST_KEYWORDS else s + "_"


def assign(routines, threshold=THRESHOLD):
    """({addr: rust name}, {addr: sidecar entry}). A chips name at `threshold` or above is the function's name; when two
    routines claim one name each gets its address appended, so a name never points at the wrong routine."""
    taken = {}
    for r in routines:
        if r.name and (r.confidence or 0) >= threshold:
            taken.setdefault(ident(r.name), []).append(r)
    names, side = {}, {}
    for r in routines:
        n = None
        if r.name and (r.confidence or 0) >= threshold:
            base = ident(r.name)
            n = base if len(taken[base]) == 1 else "%s_%s" % (base, neutral(r.addr)[3:])
        names[r.addr] = n or neutral(r.addr)
        if r.name and n is None:
            side[neutral(r.addr)] = {"address": "%#x" % r.addr, "candidate": r.name, "confidence": r.confidence, "grade": r.grade,
                                     "aliases": r.aliases}
    return names, side
