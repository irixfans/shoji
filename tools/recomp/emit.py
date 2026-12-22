"""Lift every routine of an image and write the result: one Rust module per routine, a manifest, and a names sidecar.

The manifest (manifest.json) is the interface to other tools. `routines` lists each chips routine with its address, size,
name, status and, for a lifted one, the module, the entry that takes the register file, its parameters and its callees."""
import collections
import json
import os
import signal

import jumps
import mips
import names as names_mod
import restructure
import sgifree
import tier0

SCHEMA = 1
ABI_RS = {"o32": "pub type Addr = u32;\npub type Word = u32;\npub fn wx(v: Word) -> u64 {\n    v as i32 as i64 as u64\n}\n",
          "n64": "pub type Addr = u64;\npub type Word = u64;\npub fn wx(v: Word) -> u64 {\n    v\n}\n"}


def entry_name(addr, abi_name, structured=True):
    """The register-file entry of a lifted routine: h_ for structured Rust, f_ for instruction level."""
    return "%s_%s" % ("h" if structured else "f", "%08x" % (addr & 0xFFFFFFFF) if abi_name == "o32" else "%016x" % addr)


class Slow(Exception):
    pass


def _alarm(*_):
    raise Slow()


def reason_of(e):
    """The decline reason, grouped: the text up to the first colon or parenthesis, so counts are per kind, not per operand."""
    return str(e).split(":")[0].split("(")[0].strip() or type(e).__name__


def not_code(img, r):
    """A routine the map lists but whose words are not instructions (a table, sample data, a message): a quarter undecodable, a tenth in
    4 KiB or more, or text (three quarters of the bytes printable, in 16 bytes or more)."""
    n = r.size // 4
    if r.size >= 16 and r.size < 1 << 20:
        text = b"".join(img.word(a).to_bytes(4, "big") for a in range(r.addr, r.addr + r.size, 4))
        if sum(32 <= c < 127 or c in (9, 10, 13) for c in text) * 4 >= len(text) * 3:
            return True
    bad = sum(mips.Insn(a, img.word(a)).name == "bad" for a in range(r.addr, r.addr + r.size, 4))
    return bad > 0 and (bad * 4 >= n or (r.size >= 4096 and bad * 10 >= n))


def put(path, text):
    with open(path, "w") as f:
        f.write(text)


def called_targets(img, routines):
    """Every address a jal in the image's routines calls."""
    out = set()
    for r in routines:
        for a in range(r.addr, r.addr + r.size, 4):
            w = img.word(a)
            if w >> 26 == 3:
                out.add((a + 4) & ~0x0FFFFFFF & (0xFFFFFFFFFFFFFFFF if a >> 32 else 0xFFFFFFFF) | (w & 0x3FFFFFF) << 2)
    return out | {t for r in routines for t in restructure.bal_targets(img.word, r.addr, r.size, {x.addr for x in routines})}


CODE_CALLED = set()      # the jal targets in real code only: a routine only data calls is data too
RUNS_OUT = ("runs off the image", "falls off the routine", "control flow leaves the routine")


def lift_routine(img, r, fname, sizes, timeout=30):
    """(status, fields). status is "lifted" with the Rust text, "declined" with a reason, or "not code"."""
    if not_code(img, r):
        return "not code", {"reason": "not code"}
    signal.signal(signal.SIGVTALRM, _alarm)
    signal.setitimer(signal.ITIMER_VIRTUAL, timeout)
    try:
        text, st = restructure.restructure(img.word, r.addr, r.size, sizes, fname, img.abi)
        return "lifted", {"text": text, "stats": dict(st)}
    except restructure.Unsup as e:
        if r.addr not in CODE_CALLED:
            if str(e).startswith("returns through a return address"):
                return "not code", {"reason": "a shared epilogue, not a routine"}      # the map lists the tail its neighbours branch to
            if str(e) in RUNS_OUT or str(e) == "bad":
                return "not code", {"reason": "data: its flow leaves the image or reaches an undecodable word, and nothing calls it"}
        return "declined", {"reason": reason_of(e), "detail": str(e)}
    except Slow:
        return "declined", {"reason": "timeout (%d s)" % timeout}
    except RecursionError:
        return "declined", {"reason": "recursion"}
    except Exception as e:  # a bug in the tool: counted under its own reason, never hidden
        return "declined", {"reason": "tool error: %s" % type(e).__name__, "detail": str(e)[:200]}
    finally:
        signal.setitimer(signal.ITIMER_VIRTUAL, 0)


def lift_image(img, chips, only=None, tier0_fallback=False, timeout=30):
    every = img.routines(chips)
    routines = [r for r in every if r.addr in only] if only else every
    nm, side = names_mod.assign(routines)
    sizes = {r.addr: r.size for r in every}      # a routine picked with `only` still sees its neighbours
    jumps.set_image(img, sizes)
    restructure.ARITY.clear()
    restructure.INPUTS.clear()
    restructure.CLOBBERS.clear()
    restructure.WRITES.clear()
    restructure.STACKARGS.clear()
    restructure.CALLED.clear()
    restructure.CALLED.update(called_targets(img, every))
    CODE_CALLED.clear()
    CODE_CALLED.update(called_targets(img, [r for r in every if not not_code(img, r)]))      # a data word that looks like a jal calls nothing
    out = []
    for r in routines:
        status, f = lift_routine(img, r, nm[r.addr], sizes, timeout)
        rec = {"address": r.addr, "size": r.size, "insns": r.size // 4, "rust_name": nm[r.addr], "chips_name": r.name,
               "name_confidence": r.confidence, "status": status}
        if status == "lifted":
            rec["lines"] = f["stats"].get("lines", 0)
            rec["args"] = f["stats"].get("arity", 0)
            rec["returns_value"] = not f["stats"].get("void")
            if f["stats"].get("borrowed"):
                rec["borrowed_insns"] = f["stats"]["borrowed"]
            if f["stats"].get("tail_calls"):
                rec["tail_calls"] = f["stats"]["tail_calls"]
            if f["stats"].get("constant_jumps"):
                rec["constant_jumps"] = f["stats"]["constant_jumps"]
            if f["stats"].get("jump_tables"):
                rec["jump_tables"] = f["stats"]["jump_tables"]
            rec["text"] = f["text"]
            rec["tier"] = 2
        else:
            rec["reason"] = f["reason"]
            if f.get("detail") and f["detail"] != f["reason"]:
                rec["detail"] = f["detail"]
            if tier0_fallback and img.abi == "o32":
                try:
                    t, calls = tier0.lift_function(img.word, r.addr, r.size, set(sizes), collections.Counter())
                    rec["text0"], rec["status"] = t, "instruction-level"
                except Exception as e:  # tier 0 declines floating point and some atomics
                    rec["reason0"] = reason_of(e)
        out.append(rec)
    return {"image": img, "routines": out, "names": nm, "sidecar": side}


def coverage(res):
    rs = [r for r in res["routines"] if r["status"] != "not code"]
    n, insns = len(rs), sum(r["insns"] for r in rs)
    lifted = [r for r in rs if r["status"] == "lifted"]
    why = collections.Counter(r["reason"] for r in rs if r["status"] != "lifted")
    return {"routines": n, "not_code": len(res["routines"]) - n, "lifted": len(lifted), "lifted_percent": round(100.0 * len(lifted) / n, 1) if n else 0,
            "instructions": insns, "instructions_lifted": sum(r["insns"] for r in lifted),
            "declined_by_reason": dict(why.most_common())}


def manifest(res):
    img = res["image"]
    rs = []
    for r in res["routines"]:
        m = {k: v for k, v in r.items() if k not in ("text", "text0")}
        m["address"] = "%#x" % r["address"]
        if r["status"] == "lifted":
            m["module"] = "routines/%s.rs" % r["rust_name"]
            m["entry"] = entry_name(r["address"], img.abi)
        rs.append(m)
    return {"schema": SCHEMA, "image": {"name": img.name, "abi": img.abi, "file": os.path.basename(img.file), "chips": img.chips_json,
                                         "segment": img.segment}, "coverage": dict(coverage(res), external_calls=["%#x" % t for t in sgifree.external_calls(res)]),
            "routines": rs}


def write(res, outdir, dispatch=True):
    os.makedirs(os.path.join(outdir, "routines"), exist_ok=True)
    mods = []
    for r in res["routines"]:
        text = r.get("text") or r.get("text0")
        if not text:
            continue
        mods.append(r["rust_name"])
        head = "use crate::abi::*;\nuse crate::dispatch::*;\nuse crate::rt::*;\n" + ("" if r.get("text") else "use core::arch::asm;\n") + "\n"
        put(os.path.join(outdir, "routines", r["rust_name"] + ".rs"), head + text + "\n")
    put(os.path.join(outdir, "routines", "mod.rs"), "".join("pub mod %s;\n" % m for m in mods))
    disp = []
    ab = res["image"].abi
    for r in res["routines"]:
        if dispatch and (r.get("text") or r.get("text0")):
            a = r["address"]
            disp.append("        %#x => routines::%s::%s(g)," % (a, r["rust_name"], entry_name(a, ab, bool(r.get("text")))))
    put(os.path.join(outdir, "abi.rs"), ABI_RS[ab])
    put(os.path.join(outdir, "dispatch.rs"),
        "use crate::abi::*;\nuse crate::rt::*;\nuse crate::routines;\n\n"
        "pub unsafe fn callg(g: &mut Regs, t: Addr, a: &[Word]) -> Word {\n    for (k, v) in a.iter().enumerate() {\n        g.r[4 + k] = wx(*v);\n    }\n    call(g, t);\n    g.r[2] as Word\n}\n\n"
        "pub unsafe fn callh(g: &mut Regs, f: unsafe fn(&mut Regs), a: &[Word]) -> Word {\n    for (k, v) in a.iter().enumerate() {\n        g.r[4 + k] = wx(*v);\n    }\n    f(g);\n    g.r[2] as Word\n}\n\n"
        "pub unsafe fn ret_v1(g: &Regs) -> Word {\n    g.r[3] as Word\n}\n\n"
        "pub unsafe fn call(g: &mut Regs, t: Addr) {\n    match t {\n" + "\n".join(disp) + "\n        _ => guest_call(g, t),\n    }\n}\n")
    put(os.path.join(outdir, "lib.rs"), "#![no_std]\n#![feature(asm_experimental_arch)]\npub mod abi;\npub mod dispatch;\npub mod routines;\npub mod rt;\n")
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "rt", "rt.rs")) as f:
        put(os.path.join(outdir, "rt.rs"), f.read().replace("static mut GCR", "pub static mut GCR"))
    put(os.path.join(outdir, "manifest.json"), json.dumps(manifest(res), indent=1) + "\n")
    put(os.path.join(outdir, "names.sidecar.json"), json.dumps(res["sidecar"], indent=1, sort_keys=True) + "\n")
