"""The build check: a recomp output carries no SGI instruction words as code, and says which calls still leave it.

Rust that spells our own privileged instructions (`mfc0`, `cache`) is ours. What must not appear is SGI's encoding of anything: a data
directive in an asm string, a word of the image handed to the unsupported-instruction stop, or a run of consecutive image words
written out as literals."""
import os
import re

DIRECTIVE = re.compile(r"\.(word|long|4byte|inst|byte|hword|short|2byte|dword|quad|8byte)\b")
LITERAL = re.compile(r"\b(0x[0-9a-fA-F_]+|\d+)(?:u32|u64)?\b")
CALLS = re.compile(r"\bcall[gh]?\(g, (?:h_[0-9a-f]+|(0x[0-9a-f]+))")
RUN = 3      # consecutive image words in a literal list that make a block of code


def words_of(img):
    """{word: [addresses]} of the image's aligned words that decode as an instruction other than a nop."""
    out = {}
    for lo, hi, _ in img.chunks:
        for a in range(lo, hi, 4):
            w = img.word(a)
            if w:
                out.setdefault(w, []).append(a)
    return out


def check_text(img, text, where, index=None):
    """[(where, line number, what)] found in one file of the output."""
    found = []
    index = index if index is not None else words_of(img)
    for n, line in enumerate(text.splitlines(), 1):
        if DIRECTIVE.search(line) and '"' in line:
            found.append((where, n, "a data directive in an asm string: " + line.strip()[:60]))
        if "unsupported(" in line:
            for m in LITERAL.finditer(line.split("unsupported(", 1)[1].split(")")[0]):
                v = int(m.group(1).replace("_", ""), 0)
                if v in index and v > 0xFFFF:
                    found.append((where, n, "an image word %#x passed to unsupported" % v))
        nums = [int(m.group(1).replace("_", ""), 0) for m in LITERAL.finditer(line)]
        for k in range(len(nums) - RUN + 1):
            run = nums[k:k + RUN]
            if min(run) <= 0xFFFF or max(run) < 1 << 26 or len(set(run)) == 1:      # small numbers and repeats are data, not a block of code
                continue
            heads = index.get(nums[k], ())
            for a in heads:
                if all(img.has(a + 4 * j) and img.word(a + 4 * j) == nums[k + j] for j in range(RUN)):
                    found.append((where, n, "%d consecutive image words from %#x as literals" % (RUN, a)))
                    break
    return found


def check_tree(img, outdir):
    """Every .rs file of a recomp output directory."""
    found, index = [], words_of(img)
    for root, _, files in os.walk(outdir):
        for f in sorted(files):
            if f.endswith(".rs"):
                path = os.path.join(root, f)
                with open(path) as fh:
                    found += check_text(img, fh.read(), os.path.relpath(path, outdir), index)
    return found


def external_calls(res):
    """Addresses a lifted routine calls that recomp did not lift: with the dispatch they go to the embedder's hook, never to SGI's bytes."""
    lifted = {r["address"] for r in res["routines"] if r.get("text") or r.get("text0")}
    out = set()
    for r in res["routines"]:
        for t in (r.get("text"), r.get("text0")):
            for m in CALLS.finditer(t or ""):
                if m.group(1) and int(m.group(1), 16) not in lifted:
                    out.add(int(m.group(1), 16))
    return sorted(out)
