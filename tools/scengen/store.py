"""What is committed: seeds and compact results, not scenarios.

A generated set is a function of the image, the generator and a seed, so the repository keeps one small index per image
(`data/<image>.json`): the generation parameters and, for each routine, a short hash of every scenario (its input and SGI's recorded
outcome). `scengen expand` regenerates the scenario files from it into an ignored directory and refuses a set whose hashes differ;
`scengen verify` is the same check without keeping the files.
"""
import json
import os

import scenario

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "data")
OUT = os.path.join(HERE, "out")        # expanded scenario files (ignored by git)
VERSION = 1                            # bump when a change to the generator changes what it writes


def index_path(image, data=DATA):
    return os.path.join(data, image + ".json")


def record(f):
    """One routine's index entry from its scenario file."""
    return {"name": f.get("name", ""), "size": f["size"], "dev": [scenario.digest(s) for s in f["scenarios"] if s["set"] == "dev"],
            "held": [scenario.digest(s) for s in f["scenarios"] if s["set"] == "held"]}


def write_index(path, header, records):
    """The header on a line, one routine per line."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write("{" + json.dumps(header, sort_keys=True, separators=(",", ":"))[1:-1] + ',"routines":{\n')
        f.write(",\n".join('"%s":%s' % (k, json.dumps(v, sort_keys=True, separators=(",", ":"))) for k, v in sorted(records.items())))
        f.write("\n}}\n")


def merged(index, records):
    """The index's routines with the entries of freshly generated `records` replacing theirs: how a few routines are regenerated alone."""
    return {**index["routines"], **records}


def read_index(path):
    with open(path) as f:
        d = json.load(f)
    if d.get("version") != VERSION:
        raise ValueError("%s: generator version %r, this tool writes %d" % (path, d.get("version"), VERSION))
    return d


def differences(index, records):
    """[(routine, what)] where freshly generated `records` differ from the committed index: a missing or extra routine, or scenarios that changed."""
    out = []
    for fn in sorted(set(index["routines"]) | set(records)):
        a, b = index["routines"].get(fn), records.get(fn)
        if a is None:
            out.append((fn, "not in the committed index"))
        elif b is None:
            out.append((fn, "not generated"))
        elif a != b:
            bad = [("dev", i) for i, (x, y) in enumerate(zip(a["dev"], b["dev"])) if x != y] + [("held", i) for i, (x, y) in enumerate(zip(a["held"], b["held"])) if x != y]
            n = (len(a["dev"]), len(a["held"]), len(b["dev"]), len(b["held"]))
            out.append((fn, "scenario counts %d+%d committed, %d+%d now" % n if n[:2] != n[2:] else "scenarios differ: %s" % bad[:4]))
    return out
