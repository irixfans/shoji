#!/usr/bin/env python3
"""Name lifted routines with an LLM: read a lifter output directory, ask for a snake_case name, a one-line summary and
the obvious parameter names of each routine whose name is missing or low confidence, and write a names file. See README.md."""
import argparse
import hashlib
import json
import math
import os
import re
import sys
import threading
from concurrent.futures import ThreadPoolExecutor

import client as cl
import context

PROMPT_VERSION = "2"
# The newest of each line the gateway lists (`llmnames.py models`).
ALIASES = {"luna": "gpt-6-luna", "terra": "gpt-6.1-terra", "sol": "gpt-6.2-sol", "haiku": "claude-haiku-5-5",
           "sonnet": "claude-sonnet-5-6", "opus": "claude-opus-5-6"}
# USD per million tokens, input and output: the vendors' published standard-tier list prices, read 2026-12-21 from Anthropic's pricing
# page and OpenAI's API pricing page. The gateway reports no prices; --price-in and --price-out override.
PRICES = {"gpt-6-luna": (0.10, 0.50), "gpt-6.1-terra": (1.00, 5.00), "gpt-6.2-sol": (2.00, 10.00),
          "claude-haiku-5-5": (0.10, 0.50), "claude-sonnet-5-6": (2.00, 10.00), "claude-opus-5-6": (4.00, 20.00),
          "claude-haiku-4-5": (1.00, 5.00)}
# A prompt longer than this is billed at a higher rate than PRICES, so it is refused rather than priced wrongly.
MAX_PROMPT = {"gpt-6-luna": 272000, "gpt-6.1-terra": 272000, "gpt-6.2-sol": 272000, "claude-haiku-5-5": 100000}
PRICE_BASIS = ("list prices (USD per million tokens, standard tier) from Anthropic's and OpenAI's published pricing pages, read 2026-12-21; "
               "the gateway reports none; spend is counted from the token usage each reply reports")
CHARS_PER_TOKEN = 2.5   # hex-heavy code tokenizes badly; erring low overestimates the input and so the reserved cost
KEYWORDS = set("""as break const continue crate else enum extern false fn for if impl in let loop match mod move mut pub ref
return self Self static struct super trait true type unsafe use where while async await dyn abstract become box do final macro
override priv typeof unsized virtual yield try gen""".split())
IDENT = re.compile(r"^[a-z][a-z0-9_]{2,63}$")
PARAM = re.compile(r"^[a-z][a-z0-9_]{0,30}$")

NAMING_RULES = """- name: a short, conventional C-style firmware name in lowercase snake_case, usually 1 to 3 words and at most 4, such as `env_get`, `scsi_alloc_cmd` or `uart_putc`: the subsystem or object first, then the verb or noun. Name the routine for its purpose in its subsystem, what a caller wants from it, as the firmware's own authors would have, not for the mechanics of its body. Put the mechanics in the summary. Do not guess a purpose the code does not show: when it is unclear, use the subsystem and the plainest short operation. Never put the address in a name.
- Be consistent with the neighbours: the callers' and callees' names are given with each routine. Reuse their subsystem prefix and their verbs for the same kind of action instead of inventing new ones."""

SYSTEM = """You name routines in firmware that was lifted from MIPS machine code to Rust. The names are ours and need not match the vendor's. For the routine you are shown, give:
""" + NAMING_RULES + """
- summary: one line, what the routine does.
- params: the routine's parameters (a0, a1, ... in order, index from 0) whose role is obvious from the code, each with a snake_case name and a Rust type such as u32, bool, or *mut u8 for a pointer into guest memory. Leave out any parameter you cannot tell.
Device registers are given as context too. Reply with the JSON object only, in this shape:
{"name": "...", "summary": "...", "params": [{"index": 0, "name": "...", "type": "..."}]}"""

SCHEMA = {"type": "object", "additionalProperties": False, "required": ["name", "summary", "params"], "properties": {
    "name": {"type": "string"}, "summary": {"type": "string"},
    "params": {"type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["index", "name", "type"],
                                           "properties": {"index": {"type": "integer"}, "name": {"type": "string"}, "type": {"type": "string"}}}}}}


class UsageError(Exception):
    pass


def resolve_model(name):
    return ALIASES.get(name, name)


def past_short_price(model, est_tokens_in):
    return est_tokens_in > MAX_PROMPT.get(resolve_model(model), float("inf"))


def prices(model, price_in, price_out):
    model = resolve_model(model)
    if price_in is not None and price_out is not None:
        return price_in, price_out
    if model not in PRICES:
        raise UsageError("no price for model %s: give --price-in and --price-out (USD per million tokens)" % model)
    return PRICES[model]


def build_prompt(image, r, regs, max_lines):
    def listing(addrs):
        shown = [image.describe(a) for a in addrs[:12]]
        if len(addrs) > 12:
            shown.append("... and %d more" % (len(addrs) - 12))
        return "\n".join("- " + s for s in shown) or "- none"

    callers = sorted(a for a in image.callers.get(r.addr, []) if a != r.addr)
    callees = [a for a in r.callees() if a != r.addr]
    touched = regs.touched(r.source)
    parts = ["Routine",
             "address: %s" % r.hex,
             "current name: %s" % image.describe(r.addr).split(" ", 1)[1],
             "arguments: %d (a0..a%d)" % (r.args, max(r.args - 1, 0)) if r.args else "arguments: none",
             "returns a value: %s" % ("yes" if r.entry.get("returns_value") else "no"),
             "", "Lifted Rust", "```rust", r.body(max_lines), "```",
             "", "Callers (%d)" % len(callers), listing(callers),
             "", "Callees (%d)" % len(callees), listing(callees),
             "", "Device registers it touches", "\n".join("- %s = %s" % t for t in touched) or "- none"]
    return SYSTEM, "\n".join(parts)


def est_tokens(*texts):
    return math.ceil(sum(len(t) for t in texts) / CHARS_PER_TOKEN)


def cost(price, tokens_in, tokens_out):
    return (tokens_in * price[0] + tokens_out * price[1]) / 1e6


class Budget:
    """Spent plus reserved-in-flight never passes the cap: a call is reserved at its worst case before it is sent."""

    def __init__(self, cap, spent=0.0):
        self.cap, self.spent, self.reserved, self.inflight = cap, spent, 0.0, 0
        self.cond = threading.Condition()

    def fits(self, worst):
        return self.spent + self.reserved + worst <= self.cap + 1e-12

    def admit(self, worst):
        """Reserve WORST, waiting for in-flight calls to settle first. False means even an idle budget cannot take it."""
        with self.cond:
            while not self.fits(worst) and self.inflight:
                self.cond.wait()
            if not self.fits(worst):
                return False
            self.reserved += worst
            self.inflight += 1
            return True

    def settle(self, worst, actual):
        with self.cond:
            self.reserved -= worst
            self.spent += actual
            self.inflight -= 1
            self.cond.notify_all()


class Cache:
    def __init__(self, path):
        self.path = path

    def key(self, model, routine):
        return hashlib.sha256(("%s\0%s\0%s" % (PROMPT_VERSION, model, routine.content_hash())).encode()).hexdigest()

    def get(self, key):
        try:
            with open(os.path.join(self.path, key + ".json")) as f:
                return json.load(f)
        except (OSError, ValueError):
            return None

    def put(self, key, entry):
        os.makedirs(self.path, exist_ok=True)
        tmp = os.path.join(self.path, "%s.%d.tmp" % (key, os.getpid()))
        with open(tmp, "w") as f:
            json.dump(entry, f, sort_keys=True)
        os.replace(tmp, os.path.join(self.path, key + ".json"))


def parse_reply(text):
    """(dict, None) or (None, why)."""
    t = text.strip()
    if t.startswith("```"):
        t = t.strip("`").removeprefix("json").strip()
    try:
        d = json.loads(t)
    except ValueError:
        return None, "reply is not JSON: %s" % text[:60].replace("\n", " ")
    if not isinstance(d, dict) or not isinstance(d.get("name"), str):
        return None, "reply has no name"
    return d, None


def check_params(raw, nargs):
    out, seen_i, seen_n = [], set(), set()
    for p in raw if isinstance(raw, list) else []:
        if not isinstance(p, dict):
            continue
        i, n, t = p.get("index"), p.get("name"), p.get("type")
        if not (isinstance(i, int) and 0 <= i < nargs and isinstance(n, str) and isinstance(t, str)):
            continue
        if not PARAM.match(n) or n in KEYWORDS or n == "g" or re.match(r"^a(rg)?\d+$", n) or i in seen_i or n in seen_n or not t.strip() or len(t) > 40:
            continue
        seen_i.add(i)
        seen_n.add(n)
        out.append({"index": i, "name": n, "type": t.strip()})
    return sorted(out, key=lambda p: p["index"])


def check_reply(d, nargs):
    """(entry, None) for a usable reply dict, else (None, why). The name may still clash and get a suffix."""
    name = d.get("name") if isinstance(d, dict) else None
    if not isinstance(name, str) or not IDENT.match(name) or name in KEYWORDS or context.NEUTRAL.match(name):
        return None, "bad name %r" % name
    summary = " ".join(str(d.get("summary", "")).split())[:200]
    return {"name": name, "summary": summary, "params": check_params(d.get("params"), nargs)}, None


def pick(image, threshold, only, sample):
    todo = [r for a, r in sorted(image.routines.items()) if image.needs_name(r, threshold) and (only is None or a in only)]
    if sample and 0 < sample < len(todo):
        todo = [todo[i * (len(todo) - 1) // (sample - 1)] for i in range(sample)] if sample > 1 else todo[:1]
    return todo


class Result:
    def __init__(self):
        self.names, self.unnamed = {}, {}
        self.spent = 0.0
        self.calls = self.cached = 0
        self.tokens_in = self.tokens_out = 0
        self.seconds = 0.0
        self.model = None


def run(image, client, model, cap, jobs, cache_dir, threshold=65, regs=None, only=None, sample=None, max_lines=400,
        max_output=4000, price_in=None, price_out=None, budget=None):
    model = resolve_model(model)
    price = prices(model, price_in, price_out)
    regs = regs or context.Regs()
    cache, budget, res = Cache(cache_dir), budget or Budget(cap), Result()
    res.model = model
    todo = pick(image, threshold, only, sample)
    replies = {}      # addr -> (text, why-not)
    lock = threading.Lock()

    def call(r, system, user, worst, key):
        try:
            rep = client.complete(system, user, SCHEMA, max_output)
        except cl.ApiError as e:
            budget.settle(worst, 0.0)
            return r.addr, None, str(e)
        known = rep.input_tokens is not None and rep.output_tokens is not None
        budget.settle(worst, cost(price, rep.input_tokens, rep.output_tokens) if known else worst)
        with lock:
            res.calls += 1
            res.tokens_in += rep.input_tokens or 0
            res.tokens_out += rep.output_tokens or 0
            res.seconds += getattr(rep, "seconds", 0.0) or 0.0
        entry = {"text": rep.text, "input_tokens": rep.input_tokens, "output_tokens": rep.output_tokens}
        cache.put(key, entry)
        return r.addr, rep.text, None

    futures = []
    capped = False
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        for r in todo:
            key = cache.key(model, r)
            hit = cache.get(key)
            if hit is not None:
                res.cached += 1
                replies[r.addr] = (hit["text"], None)
                continue
            system, user = build_prompt(image, r, regs, max_lines)
            if past_short_price(model, est_tokens(system, user)):
                replies[r.addr] = (None, "prompt is past the short-price limit for %s" % model)
                continue
            worst = cost(price, est_tokens(system, user), max_output)
            if capped or not budget.admit(worst):
                capped = True
                replies[r.addr] = (None, "spending cap reached")
                continue
            futures.append(pool.submit(call, r, system, user, worst, key))
        for f in futures:
            addr, text, why = f.result()
            replies[addr] = (text, why)
    res.spent = budget.spent
    taken = {e["rust_name"] for a, e in image.entries.items() if a not in {r.addr for r in todo}} | set(image.applied.values())
    for r in todo:
        text, why = replies[r.addr]
        if text is None:
            res.unnamed[r.addr] = why
            continue
        d, why = parse_reply(text)
        entry, why = check_reply(d, r.args) if d else (None, why)
        if not entry:
            res.unnamed[r.addr] = why
            continue
        if entry["name"] in taken:
            entry["name"] += "_%s" % r.hex[2:]
        taken.add(entry["name"])
        res.names[r.addr] = entry
    return res


def run_groups(image, client, model, cap, jobs, cache_dir, threshold=65, regs=None, only=None, sample=None, group_lines=60,
               price_in=None, price_out=None, size=16, window=0x4000, budget=None, max_lines=400, max_output=4000):
    """Name each call-graph cluster's missing names in one call, so one vocabulary covers the group; a routine in no cluster is
    named alone. Same Result as run()."""
    import evalnames as ev
    model = resolve_model(model)
    price = prices(model, price_in, price_out)
    regs = regs or context.Regs()
    budget = budget or Budget(cap)
    want = {r.addr for r in pick(image, threshold, only, sample)}
    groups = [g for g in ([a for a in grp if a in want] for grp in context.clusters(image, size, window)) if g]
    single = want - {a for g in groups for a in g}
    phase = ev.Phase("name_cluster")
    asker = ev.Asker(client, model, price, budget, Cache(cache_dir), ev.GROUP_OUTPUT)
    taken = {e["rust_name"] for a, e in image.entries.items() if a not in want} | set(image.applied.values())
    res = run(image, client, model, cap, jobs, cache_dir, threshold, regs, single, None, max_lines, max_output, price_in, price_out, budget) \
        if single else Result()
    res.model = model
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        for names, unnamed in pool.map(lambda g: ev.name_group(image, asker, phase, g, regs, group_lines, set(taken)), groups):
            res.names.update(names)
            res.unnamed.update(unnamed)
    seen = set(taken) | {e["name"] for a, e in res.names.items() if a in single}
    for a in sorted(res.names):
        if a in single:
            continue
        if res.names[a]["name"] in seen:
            res.names[a]["name"] += "_%08x" % a
        seen.add(res.names[a]["name"])
    res.calls += phase.calls
    res.cached += phase.cached
    res.tokens_in += phase.tokens_in
    res.tokens_out += phase.tokens_out
    res.spent = budget.spent
    return res


def write_names(path, res, image_name, model):
    doc = {"schema": 1, "image": image_name, "model": resolve_model(model), "source": "llm",
           "names": {"0x%08x" % a: res.names[a] for a in sorted(res.names)},
           "unnamed": {"0x%08x" % a: res.unnamed[a] for a in sorted(res.unnamed)}}
    with open(path, "w") as f:
        json.dump(doc, f, indent=1)
        f.write("\n")


def load_applied(path):
    with open(path) as f:
        return {int(a, 16): e["name"] for a, e in json.load(f)["names"].items()}


def list_models(client_factory=None):
    """Print every model id the gateway lists, with the alias and list price this tool knows for it."""
    try:
        ids = (client_factory or cl.secret-storeClient)("").list_models()
    except cl.ApiError as e:
        print("error: %s" % e, file=sys.stderr)
        return 2
    alias = {v: k for k, v in ALIASES.items()}
    for i in ids:
        p = PRICES.get(i)
        print("%-34s %-8s %s" % (i, alias.get(i, ""), "%g in, %g out USD per million" % p if p else ""))
    return 0


def main(argv=None, client_factory=None):
    argv = sys.argv[1:] if argv is None else argv
    if argv[:1] == ["eval"]:
        import evalnames
        return evalnames.main(argv[1:], client_factory)
    if argv[:1] == ["models"]:
        return list_models(client_factory)
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("lifted", help="a lifter output directory (manifest.json and routines/)")
    ap.add_argument("-o", "--out", help="the names file (default: LIFTED/names.llm.json)")
    ap.add_argument("--model", default="luna", help="luna (the default), terra, sol, haiku, sonnet, opus or a model name")
    ap.add_argument("--mode", choices=("cluster", "routine"), default="cluster",
                    help="cluster (default): one call per call-graph cluster, one vocabulary; routine: one call per routine")
    ap.add_argument("--cluster-size", type=int, default=16, help="at most this many routines to a cluster (default 16)")
    ap.add_argument("--window", type=lambda x: int(x, 0), default=0x4000, help="a cluster stays within this many bytes of its first routine")
    ap.add_argument("--cluster-lines", type=int, default=60, help="lines of each routine shown in a cluster prompt (default 60)")
    ap.add_argument("--cap", type=float, default=20.0, help="hard spending cap in USD for this run (default 20)")
    ap.add_argument("--price-in", type=float, help="USD per million input tokens, for a model with no built-in price")
    ap.add_argument("--price-out", type=float, help="USD per million output tokens")
    ap.add_argument("--jobs", type=int, default=4, help="concurrent calls (default 4, at most 8)")
    ap.add_argument("--threshold", type=int, default=65, help="a name below this confidence is asked for (default 65, as the lifter's)")
    ap.add_argument("--only", default="", help="comma-separated routine addresses")
    ap.add_argument("--sample", type=int, help="ask for N routines spread evenly over the candidates")
    ap.add_argument("--regs", help="device register ranges (JSON; default regs/IMAGE.json beside this tool)")
    ap.add_argument("--applied", help="a names file the lifter already applied, shown to the model as current names")
    ap.add_argument("--cache", help="reply cache directory (default OUT's directory, llm-cache)")
    ap.add_argument("--max-lines", type=int, default=400)
    ap.add_argument("--max-output", type=int, default=4000, help="output token limit per call, reasoning included")
    ap.add_argument("--dry-run", action="store_true", help="count what would be asked and its worst-case cost; send nothing")
    a = ap.parse_args(argv)
    try:
        image = context.Image(a.lifted, load_applied(a.applied) if a.applied else None)
        model = resolve_model(a.model)
        price = prices(model, a.price_in, a.price_out)
        regs_path = a.regs or os.path.join(os.path.dirname(os.path.abspath(__file__)), "regs", image.name + ".json")
        regs = context.Regs.load(regs_path if os.path.exists(regs_path) else None)
        out = a.out or os.path.join(a.lifted, "names.llm.json")
        cache_dir = a.cache or os.path.join(os.path.dirname(os.path.abspath(out)), "llm-cache")
        only = {int(x, 16) for x in a.only.split(",") if x} or None
        if a.dry_run and a.mode == "routine":
            todo = pick(image, a.threshold, only, a.sample)
            cache = Cache(cache_dir)
            fresh = [r for r in todo if cache.get(cache.key(model, r)) is None]
            worst = sum(cost(price, est_tokens(*build_prompt(image, r, regs, a.max_lines)), a.max_output) for r in fresh)
            print("%d routines to name, %d cached, worst case %.2f USD for the rest (cap %.2f)" % (len(todo), len(todo) - len(fresh), worst, a.cap))
            return 0
        if a.dry_run:
            import evalnames
            want = {r.addr for r in pick(image, a.threshold, only, a.sample)}
            groups = [g for g in ([x for x in grp if x in want] for grp in context.clusters(image, a.cluster_size, a.window)) if g]
            worst = sum(cost(price, est_tokens(*evalnames.group_prompt(image, g, regs, a.cluster_lines)), evalnames.GROUP_OUTPUT) for g in groups)
            lone = len(want) - sum(map(len, groups))
            print("%d routines to name in %d clusters and %d alone, worst case %.2f USD (cap %.2f), replies already cached not deducted"
                  % (len(want), len(groups), lone, worst + lone * cost(price, 2000, a.max_output), a.cap))
            return 0
        client = client_factory(model) if client_factory else cl.secret-storeClient(model)
        if a.mode == "routine":
            res = run(image, client, model, a.cap, min(max(a.jobs, 1), 8), cache_dir, a.threshold, regs, only, a.sample, a.max_lines,
                      a.max_output, a.price_in, a.price_out)
        else:
            res = run_groups(image, client, model, a.cap, min(max(a.jobs, 1), 8), cache_dir, a.threshold, regs, only, a.sample,
                             a.cluster_lines, a.price_in, a.price_out, a.cluster_size, a.window, max_lines=a.max_lines, max_output=a.max_output)
    except (UsageError, cl.ApiError, OSError, ValueError) as e:
        print("error: %s" % e, file=sys.stderr)
        return 2
    write_names(out, res, image.name, model)
    report = {"model": res.model, "calls": res.calls, "cached": res.cached, "input_tokens": res.tokens_in, "output_tokens": res.tokens_out,
              "spent_usd": round(res.spent, 6), "cap_usd": a.cap, "named": len(res.names), "unnamed": len(res.unnamed),
              "prices_usd_per_million": list(price)}
    with open(out + ".report.json", "w") as f:
        json.dump(report, f, indent=1)
        f.write("\n")
    print("named %d, left %d; %d calls, %d cached, %d tokens in, %d out, %.4f USD of %.2f cap"
          % (len(res.names), len(res.unnamed), res.calls, res.cached, res.tokens_in, res.tokens_out, res.spent, a.cap))
    return 0


if __name__ == "__main__":
    sys.exit(main())
