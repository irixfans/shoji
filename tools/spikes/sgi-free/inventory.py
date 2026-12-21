#!/usr/bin/env python3
"""Count what each PROM build takes from SGI's image, from this repository's own files (no image needed except where noted).

usage: inventory.py [--repo DIR] [--chips DIR] [--json OUT]
The counts are of source text: macro-generated items are counted once per invocation, and an `asm!` count is of macro calls."""
import argparse
import json
import os
import re
import subprocess
import sys


def asm_blocks(text):
    """[(kind, instruction_count)] of each global_asm!/naked_asm!/asm! invocation in a Rust source text."""
    out = []
    for m in re.finditer(r"\b(global_asm|naked_asm|asm)!\s*\(", text):
        i, depth = m.end(), 1
        while i < len(text) and depth:
            c = text[i]
            if c == '"':                       # skip a string literal
                i += 1
                while text[i] != '"':
                    i += 2 if text[i] == "\\" else 1
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            i += 1
        body = text[m.end():i - 1]
        n = 0
        for lit in re.findall(r'"((?:[^"\\]|\\.)*)"', body):
            for line in re.split(r"\\n|;", lit):
                line = line.strip()
                if not line or line.startswith((".", "#", "//", "/*")) or re.match(r"^[\w.$]+:$", line) or line.startswith("{") or "=" in line.split()[0:1]:
                    continue
                n += 1
        out.append((m.group(1), n))
    return out


def rs_files(d):
    for root, _, fs in os.walk(d):
        for f in fs:
            if f.endswith(".rs"):
                yield os.path.join(root, f)


def count_asm(d, skip=lambda p: False):
    c = {"naked_asm_items": 0, "naked_asm_instructions": 0, "global_asm_blocks": 0, "global_asm_instructions": 0, "asm_calls": 0, "asm_instructions": 0}
    for f in rs_files(d):
        if skip(f):
            continue
        for k, n in asm_blocks(open(f).read()):
            key = {"naked_asm": "naked_asm", "global_asm": "global_asm", "asm": "asm"}[k]
            if key == "naked_asm":
                c["naked_asm_items"] += 1
                c["naked_asm_instructions"] += n
            elif key == "global_asm":
                c["global_asm_blocks"] += 1
                c["global_asm_instructions"] += n
            else:
                c["asm_calls"] += 1
                c["asm_instructions"] += n
    return c


def func_list(path):
    out = []
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        out.append((int(off, 16), int(size, 16), name))
    return out


def src_lines(d, skip=lambda p: False):
    prod = tests = 0
    for f in rs_files(d):
        if skip(f):
            continue
        n = sum(1 for _ in open(f))
        if "/tests/" in f or f.endswith("_tests.rs"):
            tests += n
        else:
            prod += n
    return prod, tests


def ip24(repo):
    d = os.path.join(repo, "ip22", "prom")
    fl = func_list(os.path.join(d, "functions.txt"))
    sizes = {o: s for o, s, n in fl if n.startswith("fn_")}
    rebuilt = {}
    for f in sorted(os.listdir(os.path.join(d, "src"))):
        if not f.startswith("pk_") or f.startswith("pk_reve"):
            continue
        text = open(os.path.join(d, "src", f)).read()
        parts = re.split(r'#\[unsafe\(export_name = "rb_fn_([0-9a-f]+)"\)\]', text)
        for k in range(1, len(parts), 2):
            body = parts[k + 1]
            nxt = body.find("\n/// ")                     # the next item's doc comment ends this body
            body = body if nxt < 0 else body[:nxt]
            rebuilt[int(parts[k], 16)] = "asm" if "naked_asm!" in body else "rust"
    code_end = 0x4A8A0
    res = {"image_bytes": 524288, "code_bytes": code_end, "data_bytes": 524288 - code_end, "functions_listed": len(sizes),
           "functions_bytes": sum(sizes.values()), "rebuilt_functions": len(rebuilt),
           "rebuilt_rust": sum(v == "rust" for v in rebuilt.values()), "rebuilt_naked_asm": sum(v == "asm" for v in rebuilt.values()),
           "rebuilt_rust_bytes_in_sgi_ranges": sum(sizes.get(o, 0) for o, v in rebuilt.items() if v == "rust"),
           "rebuilt_asm_bytes": sum(sizes.get(o, 0) for o, v in rebuilt.items() if v == "asm"),
           "not_rebuilt_functions": len(sizes) - len(rebuilt), "not_rebuilt_bytes": sum(s for o, s in sizes.items() if o not in rebuilt)}
    res["asm"] = count_asm(os.path.join(d, "src"), lambda p: "/pk_reve" in p or "/pk_" not in p and False)
    res["asm_ip24_modules_only"] = count_asm(os.path.join(d, "src"), lambda p: "/pk_reve" in p or not os.path.basename(p).startswith("pk_"))
    res["lines"] = src_lines(os.path.join(d, "src"))
    return res


def o2(repo):
    d = os.path.join(repo, "ip32", "prom")
    mods = json.load(open(os.path.join(d, "firmware-modules.json")))
    ml = mods.get("modules", mods)
    res = {"modules": len(ml) if hasattr(ml, "__len__") else None}
    res["asm"] = count_asm(d)
    res["lines"] = src_lines(d)
    assets = []
    for f in sorted(os.listdir(os.path.join(d, "firmware", "assets.d"))):
        if f.endswith(".txt") and f != "README.txt":
            for line in open(os.path.join(d, "firmware", "assets.d", f)):
                line = line.split("#")[0].strip()
                if line:
                    n, lo, hi = line.split()
                    assets.append((n, int(hi, 16) - int(lo, 16)))
    res["assets"] = assets
    res["assets_bytes"] = sum(s for _, s in assets)
    pat = re.compile(r"(?:static|const)\s+(?:mut\s+)?([A-Z0-9_]+)\s*:\s*(?:&(?:'static\s+)?)?\[\s*(u8|i8|u16|i16|u32|i32|u64|i64)\s*;\s*(\d+)\s*\]")
    sz = {"u8": 1, "i8": 1, "u16": 2, "i16": 2, "u32": 4, "i32": 4, "u64": 8, "i64": 8}
    tables = [(m.group(1), int(m.group(3)) * sz[m.group(2)]) for f in rs_files(d) if "test" not in f for m in pat.finditer(open(f).read())]
    res["rust_tables"] = {"count": len(tables), "bytes": sum(b for _, b in tables)}
    res["keyboard_layout_source_bytes"] = os.path.getsize(os.path.join(d, "firmware", "src", "keyboard_ps2_layouts.rs"))
    rec = json.load(open(os.path.join(repo, "tools", "pack", "env-record.json")))
    res["env_record"] = {"header_bytes": len(rec["header"]) // 2, "defaults": len(rec["defaults"])}
    return res


def big(repo, fam):
    d = os.path.join(repo, fam, "prom")
    fl = func_list(os.path.join(d, "functions.txt"))
    res = {"functions_listed": len(fl), "functions_bytes": sum(s for _, s, _ in fl)}
    res["asm"] = count_asm(os.path.join(d, "src"))
    res["lines"] = src_lines(os.path.join(d, "src"))
    n = 0
    for f in rs_files(os.path.join(d, "src")):
        n += len(re.findall(r'export_name = "rb_fn_', open(f).read()))
    res["literal_export_names"] = n
    b = os.path.join(repo, fam, "baseio")
    if os.path.exists(os.path.join(b, "functions.txt")):
        bl = func_list(os.path.join(b, "functions.txt"))
        res["baseio"] = {"functions_listed": len(bl), "functions_bytes": sum(s for _, s, _ in bl), "asm": count_asm(os.path.join(b, "src")),
                         "lines": src_lines(os.path.join(b, "src"))}
        res["baseio"]["literal_export_names"] = sum(len(re.findall(r'export_name = "rb_fn_', open(f).read())) for f in rs_files(os.path.join(b, "src")))
    dm = os.path.join(d, "data.txt")
    if os.path.exists(dm):
        out = subprocess.run([sys.executable, os.path.join(repo, "tools", "pack", "datamap.py"), "report", dm], capture_output=True, text=True).stdout
        res["datamap"] = {m.group(1): (int(m.group(2)), int(m.group(3))) for m in re.finditer(r"^(\w+)\s+(\d+) spans\s+(\d+) bytes", out, re.M)}
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", ".."))
    ap.add_argument("--json", default="")
    a = ap.parse_args()
    r = os.path.abspath(a.repo)
    out = {"o2": o2(r), "indy": ip24(r), "octane": big(r, "ip30"), "ip27": big(r, "ip27"), "ip35": big(r, "ip35")}
    s = json.dumps(out, indent=1)
    print(s)
    if a.json:
        open(a.json, "w").write(s + "\n")


if __name__ == "__main__":
    main()
