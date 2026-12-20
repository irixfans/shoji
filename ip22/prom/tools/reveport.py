#!/usr/bin/env python3
"""Write a Rev E module from an IP24 work package: the functions the two images share, at their Rev E offsets.

usage: reveport.py PK_SRC.rs REVE_MAP.txt OUT.rs

Each function of the package whose routine the map pairs, and whose callees the map pairs too, is copied with every `fn_<offset>`
(its own section and export name, the callees it jumps to, the extern declarations) renamed to the Rev E offset. The two images hold
the same words there apart from `j` and `jal` targets, so the Rust says the same thing. Functions the map does not pair, or whose
callees it does not, are left out. `reve-skip.txt` beside the map names further functions to leave out (with
no scenario to run them against). The copy proves nothing alone: `tools/promdiff/scenarios_ip22.py` runs each against the Rev E image.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import revemap  # noqa: E402

REF = re.compile(r"fn_([0-9a-f]{5})(?![0-9a-f])")
OWN = re.compile(r'(?:export_name = |wrapper!\()"rb_fn_([0-9a-f]{5})"')
STRING = re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'')


def chunks(text):
    """The file's top-level items, each with the comment and attribute lines before it; the blank lines between are dropped."""
    out, cur, depth = [], [], 0
    for line in text.split("\n"):
        code = STRING.sub("", line).split("//")[0]
        if not cur and not line.strip():
            continue
        cur.append(line)
        depth += sum(code.count(c) for c in "({[") - sum(code.count(c) for c in ")}]")
        started = any(l.strip() and not l.startswith(("//", "#[")) for l in cur)
        if started and depth == 0 and code.rstrip().endswith((";", "}")):
            out.append("\n".join(cur))
            cur = []
    if any(l.strip() for l in cur):
        raise ValueError("an item does not end: %r" % cur[:2])
    return out


def is_comment(line):
    return line.lstrip().startswith("//")


def prune(text):
    """Drop what the kept items do not use: the wrapper macro when no wrapper is left, and the `use` names nothing names."""
    uses = lambda n: re.search(r"\b%s\b" % re.escape(n), re.sub(r"^use .*$", "", text, flags=re.M))
    parts = text.split("\n\n")
    if not any(p.startswith("wrapper!(") for p in parts):
        parts = [p for p in parts if "macro_rules! wrapper" not in p]
    text = "\n\n".join(parts)
    # an extern declaration or a constant that no kept item names
    named = lambda n, skip: re.search(r"\b%s\b" % re.escape(n), "\n".join(l for l in text.split("\n") if skip not in l))
    parts = []
    for part in text.split("\n\n"):
        m = re.match(r"(?:///.*\n)*const (\w+):", part)
        if m and m.group(1) != "_" and not named(m.group(1), "const %s:" % m.group(1)):
            continue
        if re.search(r"^unsafe extern \"C\" \{", part, flags=re.M):
            part = "\n".join(l for l in part.split("\n") if not re.match(r"\s+fn (fn_[0-9a-f]{5})\(", l) or named(re.match(r"\s+fn (\w+)", l).group(1), l))
            if len(part.split("\n")) <= 2:
                continue
        parts.append(part)
    text = "\n\n".join(parts)
    def fix(m):
        names = [n.strip() for n in m.group(1).split(",") if n.strip()]
        names = [n for n in names if uses(n)]
        return "use crate::hw::{%s};" % ", ".join(names) if len(names) > 1 else "use crate::hw::%s;" % names[0] if names else ""
    text = re.sub(r"^use crate::hw::\{([^}]*)\};$", fix, text, flags=re.M)
    text = re.sub(r"^use crate::hw::(\w+);$", lambda m: m.group(0) if uses(m.group(1)) else "", text, flags=re.M)
    if not re.search(r"\bnaked_asm!", text):
        text = re.sub(r"^use core::arch::naked_asm;\n", "", text, flags=re.M)
    return re.sub(r"\n{3,}", "\n\n", text).strip("\n")


def port(src, pairs, skip=()):
    """The text of the Rev E module for the IP24 package `src`, and the (IP24, Rev E) offsets of the functions it holds."""
    kept, held = [], []
    for chunk in chunks(src):
        chunk = "\n".join(l for l in chunk.split("\n") if not l.startswith("//!"))
        own = [int(m, 16) for m in OWN.findall(chunk)]
        code = "\n".join(l for l in chunk.split("\n") if not is_comment(l))
        refs = {int(m, 16) for m in REF.findall(code)}
        if own:
            if any(o not in pairs or o in skip for o in own) or any(r not in pairs and r not in own for r in refs):
                continue
            held += [(o, pairs[o]) for o in own]
        elif code.lstrip().startswith("unsafe extern"):
            chunk = "\n".join(l for l in chunk.split("\n") if not REF.search(l) or all(int(m, 16) in pairs for m in REF.findall(l)))
        elif code.lstrip().startswith("const _:"):
            if any(r not in pairs for r in refs):
                continue
        kept.append(chunk)
    text = "\n\n".join(kept)
    text = prune(text)
    text = REF.sub(lambda m: "fn_%05x" % pairs.get(int(m.group(1), 16), int(m.group(1), 16)) if int(m.group(1), 16) in pairs else m.group(0), text)
    return text, held


def skipped(path):
    """The IP24 offsets of the functions that stay out of the Rev E modules, from `reve-skip.txt` (offset, then the reason)."""
    if not os.path.exists(path):
        return set()
    with open(path) as f:
        return {int(l.split()[0], 16) for l in f if l.strip() and not l.startswith("#")}


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    skip = skipped(os.path.join(os.path.dirname(argv[2]), "reve-skip.txt"))
    with open(argv[1]) as f:
        src = f.read()
    text, held = port(src, revemap.read(argv[2]), skip)
    pk = os.path.basename(argv[1])[:-3]
    head = ("//! Rev E work package %s: the %d functions of `%s.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).\n"
            "//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.\n\n" % (pk[3:], len(held), pk))
    with open(argv[3], "w") as f:
        f.write(head + text + "\n")
    print("%d functions ported" % len(held))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
