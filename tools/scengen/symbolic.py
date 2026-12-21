"""Optional path enumeration with angr for what fuzzing missed: `uv run --with angr tools/scengen/scengen gen --angr SECONDS`.

angr 10.0.9 lifts the O2's MIPS32 big-endian code (`archinfo.ArchMIPS32`, `Endness.BE`). A solved path is only a candidate input:
it runs on SGI's bytes and is kept by the same coverage rule as a fuzzed one.
"""
import collections
import time

import mips
from inputs import ARENA, Input

M32 = 0xFFFFFFFF
SENTINEL = 0x82F00000
SYM_ARENA = 0x1000
_P = {}


def available():
    try:
        import angr  # noqa: F401
        return True
    except ImportError:
        return False


def project(img):
    if "p" not in _P:
        import io

        import angr
        import archinfo
        blob = bytes(img.ram)
        arch = archinfo.ArchMIPS32(archinfo.Endness.BE)
        _P["p"] = angr.Project(io.BytesIO(blob), main_opts={"backend": "blob", "arch": arch, "base_addr": img.base, "entry_point": img.base},
                               auto_load_libs=False)
    return _P["p"]


def pointer_args(entries):
    """Argument positions that held an arena address the routine then read near."""
    out = set()
    for e in entries:
        for k, v in enumerate(e.inp.args):
            if ARENA <= v < ARENA + 0x2000 and any(v <= ea < v + 0x400 for ea, _ in e.eas):
                out.add(k)
    return out


def paths(img, ctx, entries, seconds, max_found=40):
    """Candidate inputs (Input) for the blocks no clean fuzzed run reached; [] when angr is absent, nothing is missing, or nothing was found."""
    if not available() or seconds <= 0:
        return []
    import logging
    import angr
    logging.getLogger("angr").setLevel(logging.ERROR)     # it warns on every unconstrained read, which is most of what it does here
    try:
        from angr import claripy      # angr 10 carries it
    except ImportError:
        import claripy
    covered = set()
    for e in entries:
        if e.clean:
            covered |= e.feats
    targets = {a for a in ctx.cfg.leaders if a not in covered}
    if not targets:
        return []
    proj = project(img)
    t0 = time.time()
    ptrs = pointer_args(entries) | ctx.ptrs
    st = proj.factory.blank_state(addr=ctx.fn)
    arena = claripy.BVS("arena", 8 * SYM_ARENA)
    st.memory.store(ARENA, arena)
    args = []
    for k in range(4):
        if k in ptrs:
            v = claripy.BVV(ARENA + 0x400 * k, 32)
        elif k in ctx.used:
            v = claripy.BVS("a%d" % k, 32)
        else:
            v = claripy.BVV(0, 32)
        args.append(v)
        setattr(st.regs, "a%d" % k, v)
    st.regs.sp = claripy.BVV(0x80EFFF00, 32)
    st.regs.ra = claripy.BVV(SENTINEL, 32)
    window = lambda v, n=0x800: claripy.And(claripy.UGE(v, ARENA), claripy.ULT(v, ARENA + n))
    glob = []
    for ea, size, is_store in ctx.globals:
        if is_store or size > 4:
            continue
        g = claripy.BVS("g_%08x" % ea, 8 * size)
        st.memory.store(ea, g)
        if size == 4:
            st.add_constraints(claripy.Or(g == 0, window(g)))
        glob.append((ea, size, g))
    st.globals["dev"] = ()
    st.globals["rets"] = ()
    ncall = collections.Counter()

    def make_stub(t):
        class Stub(angr.SimProcedure):
            def run(self):
                n = sum(1 for (tt, _, _) in self.state.globals["rets"] if tt == t)
                v = claripy.BVS("ret_%08x_%d" % (t, n), 32)
                self.state.add_constraints(claripy.Or(claripy.ULT(v, 0x100), window(v), v == M32))
                self.state.globals["rets"] = self.state.globals["rets"] + ((t, n, v),)
                return v
        return Stub

    class Ret(angr.SimProcedure):
        NO_RET = True

        def run(self):
            self.exit(0)

    for t in ctx.stubs:
        if t != ctx.fn:
            proj.hook(t, make_stub(t)(), replace=True)
    proj.hook(SENTINEL, Ret(), replace=True)

    def on_read(state):
        addr = state.inspect.mem_read_address
        if state.solver.symbolic(addr):
            return
        a = state.solver.eval(addr)
        if 0xA0000000 <= a < 0xC0000000 and 0x10000000 <= (a & 0x1FFFFFFF) < 0x20000000:
            state.globals["dev"] = state.globals["dev"] + ((state.inspect.mem_read_expr, state.inspect.mem_read_length),)

    st.inspect.b("mem_read", when=angr.BP_AFTER, action=on_read)

    class Bound(angr.exploration_techniques.ExplorationTechnique):
        def filter(self, simgr, state, **kw):
            c = collections.Counter(state.history.bbl_addrs)
            return "pruned" if c and c.most_common(1)[0][1] > 4 else simgr.filter(state, **kw)

    simgr = proj.factory.simgr(st)
    simgr.use_technique(angr.exploration_techniques.DFS())
    simgr.use_technique(Bound())
    steps = 0
    while simgr.active and time.time() - t0 < seconds and len(simgr.deadended) < max_found and steps < 4000:
        simgr.step()
        steps += 1
    out, left = [], set(targets)
    for s in simgr.deadended:
        hit = set(s.history.bbl_addrs) & left
        if not hit:
            continue
        inp = solve(s, ctx, args, arena, glob)
        if inp is not None:
            out.append(inp)
            left -= hit
    return out


def solve(s, ctx, args, arena, glob):
    try:
        inp = Input()
        for k, a in enumerate(args):
            inp.args[k] = s.solver.eval(a)
        raw = s.solver.eval(arena, cast_to=bytes)
        inp.arena[:len(raw)] = raw
        for ea, size, g in glob:
            inp.fw[ea] = s.solver.eval(g).to_bytes(size, "big")
        for t, n, v in s.globals["rets"]:
            inp.calls.setdefault(t, []).append((s.solver.eval(v), 0))
        inp.dev = [s.solver.eval(e) & M32 for e, ln in s.globals["dev"]]
        return inp
    except Exception:
        return None
