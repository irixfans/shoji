#!/usr/bin/env python3
"""Evaluate LLM routine names against SGI's own, held out, and check that a group of names reads coherently. See README.md.

The reference is the manifest's chips_name. It is never shown to the naming model: the routines under test are blinded
(no name, no map candidate, no mention in any routine's text) and every prompt is checked for the reference before a call.
"""
import argparse
import collections
import hashlib
import json
import os
import re
import sys
import threading
from concurrent.futures import ThreadPoolExecutor

import client as cl
import context
import llmnames as ln

VERDICTS = {"same": 1.0, "similar": 2 / 3, "related": 1 / 3, "unrelated": 0.0}
CLASH = re.compile(r"_[0-9a-f]{8}$")
NAME_OUTPUT = 4000
GROUP_OUTPUT = 8000
JUDGE_OUTPUT = 4000

GROUP_SYSTEM = """You name routines in firmware that was lifted from MIPS machine code to Rust. You are shown a group of routines that call one another, from one stretch of the image, and you name them together as one body of code, as the firmware's own authors would have. The names are ours and need not match the vendor's. For each routine give name, summary and params:
""" + ln.NAMING_RULES + """
- summary: one line, what the routine does.
- params: the parameters (a0, a1, ... in order, index from 0) whose role is obvious, each with a snake_case name and a Rust type.
Because the names will be read together:
- one word for one concept and one verb for one kind of action (not init_ in one place and setup_ in another for the same thing);
- every routine in the group belongs to the subsystem the group evidently belongs to, and the subsystems the code does not mix stay unmixed;
- every routine has a different name.
Reply with the JSON object only, in this shape, with every routine of the group exactly once, by address:
{"routines": [{"address": "0x...", "name": "...", "summary": "...", "params": [{"index": 0, "name": "...", "type": "..."}]}]}"""

GROUP_SCHEMA = {"type": "object", "additionalProperties": False, "required": ["routines"], "properties": {"routines": {
    "type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["address", "name", "summary", "params"],
                               "properties": dict(ln.SCHEMA["properties"], address={"type": "string"})}}}}

AGREE_SYSTEM = """You compare two names for the same routine in firmware: a reference name given by the vendor's own source, and a name someone else gave it after reading the code. For each numbered pair say how well the second name says what the first one says:
- same: the same operation, whatever the wording (synonyms and abbreviations count);
- similar: the same operation, but one name is clearly more or less specific, or stresses a different part of it;
- related: the same subsystem or the same task, but a different operation;
- unrelated: a different thing.
Judge the names and the one-line summary only. Give a few words of reason for each. Reply with the JSON object only: {"items": [{"index": n, "verdict": "...", "reason": "..."}]}."""

AGREE_SCHEMA = {"type": "object", "additionalProperties": False, "required": ["items"], "properties": {"items": {
    "type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["index", "verdict", "reason"],
                               "properties": {"index": {"type": "integer"}, "verdict": {"type": "string", "enum": list(VERDICTS)},
                                              "reason": {"type": "string"}}}}}}

COHERENCE_SYSTEM = """You judge whether a group of routine names reads coherently. The routines are from one stretch of a firmware image and call one another; you see each name (with a one-line summary where there is one) and the calls inside the group. Score each from 1 (poor) to 5 (excellent):
- terminology: the same concept is named the same way each time, and different concepts differently;
- verbs: one verb for one kind of action, used the same way throughout;
- domain: every name fits the one subsystem the group evidently belongs to, with no routine named for an unrelated subsystem (a graphics name in a serial path, say), and no two routines given contradictory purposes.
Then list the specific problems, each a short sentence naming the routines. An empty list means none. Judge the names as a reader would, not the guessed code. Reply with the JSON object only: {"terminology": n, "verbs": n, "domain": n, "issues": ["..."]}."""

COHERENCE_SCHEMA = {"type": "object", "additionalProperties": False, "required": ["terminology", "verbs", "domain", "issues"],
                    "properties": {"terminology": {"type": "integer"}, "verbs": {"type": "integer"}, "domain": {"type": "integer"},
                                   "issues": {"type": "array", "items": {"type": "string"}}}}


class EvalError(Exception):
    pass


def tokens(name):
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1 \2", name)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1 \2", s)
    return [t for t in re.split(r"[^A-Za-z0-9]+", s.lower()) if t and not t.isdigit()]


def _same_token(a, b):
    return a == b or (min(len(a), len(b)) >= 3 and (a.startswith(b) or b.startswith(a)))


def lexical(ref, ours):
    """Dice score over name tokens (snake and camel case split; a shared prefix of 3 or more letters matches)."""
    ta, tb = tokens(ref), tokens(CLASH.sub("", ours))
    if not ta or not tb:
        return 0.0
    used, hit = set(), 0
    for x in ta:
        for j, y in enumerate(tb):
            if j not in used and _same_token(x, y):
                used.add(j)
                hit += 1
                break
    return 2 * hit / (len(ta) + len(tb))


def leaks(text, names):
    """The reference NAMES that appear in TEXT as identifiers, in any letter case."""
    return {n for n in names if re.search(r"(?<![A-Za-z0-9_])%s(?![A-Za-z0-9_])" % re.escape(n), text, re.I)}


def pick_clusters(groups, held, sample, min_held):
    """Groups with at least MIN_HELD held-out routines, spread evenly over the image, enough of them for SAMPLE routines."""
    eligible = [g for g in groups if len(held.intersection(g)) >= min_held]
    for k in range(1, len(eligible) + 1):
        chosen = [eligible[i * (len(eligible) - 1) // (k - 1)] for i in range(k)] if k > 1 else [eligible[0]]
        if len(set(map(tuple, chosen))) == k and sum(map(len, chosen)) >= sample:
            return chosen
    return eligible


class Phase:
    def __init__(self, name):
        self.name, self.calls, self.cached, self.tokens_in, self.tokens_out, self.usd, self.seconds = name, 0, 0, 0, 0, 0.0, 0.0
        self.lock = threading.Lock()

    def add(self, calls=0, cached=0, tin=0, tout=0, usd=0.0, seconds=0.0):
        with self.lock:
            self.seconds += seconds
            self.calls += calls
            self.cached += cached
            self.tokens_in += tin
            self.tokens_out += tout
            self.usd += usd

    def as_dict(self):
        return {"calls": self.calls, "cached": self.cached, "input_tokens": self.tokens_in, "output_tokens": self.tokens_out,
                "usd": round(self.usd, 6), "seconds": round(self.seconds, 3)}


class Asker:
    """One model with a price, a shared budget and a reply cache; a call is reserved at its worst case before it is sent.
    RUN numbers a repeat of the same question, so a second judging run is a new call and not a cache hit."""

    def __init__(self, client, model, price, budget, cache, max_output, run=0):
        self.client, self.model, self.price, self.budget, self.cache, self.max_output, self.run = client, model, price, budget, cache, max_output, run

    def key(self, system, user):
        return hashlib.sha256(("eval\0%s\0%s\0%s\0%d\0%d" % (self.model, system, user, self.max_output, self.run)).encode()).hexdigest()

    def ask(self, phase, system, user, schema):
        """(text, None) or (None, why)."""
        key = self.key(system, user)
        hit = self.cache.get(key)
        if hit is not None:
            phase.add(cached=1)
            return hit["text"], None
        if ln.past_short_price(self.model, ln.est_tokens(system, user)):
            return None, "prompt is past the short-price limit for %s" % self.model
        worst = ln.cost(self.price, ln.est_tokens(system, user), self.max_output)
        if not self.budget.admit(worst):
            return None, "spending cap reached"
        try:
            rep = self.client.complete(system, user, schema, self.max_output)
        except cl.ApiError as e:
            self.budget.settle(worst, 0.0)
            return None, str(e)
        known = rep.input_tokens is not None and rep.output_tokens is not None
        usd = ln.cost(self.price, rep.input_tokens, rep.output_tokens) if known else worst
        self.budget.settle(worst, usd)
        phase.add(calls=1, tin=rep.input_tokens or 0, tout=rep.output_tokens or 0, usd=usd, seconds=getattr(rep, "seconds", 0.0) or 0.0)
        self.cache.put(key, {"text": rep.text, "input_tokens": rep.input_tokens, "output_tokens": rep.output_tokens})
        return rep.text, None


def _json(text):
    t = text.strip()
    if t.startswith("```"):
        t = t.strip("`").removeprefix("json").strip()
    try:
        return json.loads(t)
    except ValueError:
        return None


def group_prompt(image, members, regs, max_lines):
    inside = set(members)

    def listing(addrs):
        shown = [image.describe(a) for a in addrs[:8]]
        if len(addrs) > 8:
            shown.append("... and %d more" % (len(addrs) - 8))
        return "\n".join("- " + x for x in shown) or "- none"

    parts = ["Group of %d routines" % len(members)]
    for a in members:
        r = image.routines[a]
        touched = regs.touched(r.source)
        callers = sorted(c for c in image.callers.get(a, []) if c not in inside and c != a)
        callees = [c for c in r.callees() if c not in inside and c != a]
        parts += ["", "Routine", "address: %s" % r.hex, "current name: %s" % image.current_name(a),
                  "arguments: %d (a0..a%d)" % (r.args, max(r.args - 1, 0)) if r.args else "arguments: none",
                  "returns a value: %s" % ("yes" if r.entry.get("returns_value") else "no"),
                  "Lifted Rust", "```rust", r.body(max_lines), "```",
                  "Device registers it touches: " + (", ".join("%s = %s" % t for t in touched) or "none"),
                  "Called from outside the group (%d)" % len(callers), listing(callers),
                  "Calls outside the group (%d)" % len(callees), listing(callees)]
    edges = ["- 0x%08x calls 0x%08x" % (a, c) for a in members for c in image.routines[a].callees() if c in inside and c != a]
    parts += ["", "Calls inside the group", "\n".join(edges) or "- none"]
    return GROUP_SYSTEM, "\n".join(parts)


def name_group(image, asker, phase, members, regs, max_lines, taken=None):
    """Name MEMBERS in one call: ({addr: entry}, {addr: why}). Names are checked as a single routine's are."""
    system, user = group_prompt(image, members, regs, max_lines)
    text, why = asker.ask(phase, system, user, GROUP_SCHEMA)
    if text is None:
        return {}, {a: why for a in members}
    d = _json(text)
    rows = d.get("routines") if isinstance(d, dict) else d
    if not isinstance(rows, list):
        return {}, {a: "reply has no routines" for a in members}
    by = {}
    for row in rows:
        if isinstance(row, dict) and isinstance(row.get("address"), str):
            try:
                by[int(row["address"], 16)] = row
            except ValueError:
                pass
    names, unnamed = {}, {}
    taken = set() if taken is None else taken
    for a in members:
        entry, why = ln.check_reply(by.get(a), image.routines[a].args) if a in by else (None, "not in the reply")
        if not entry:
            unnamed[a] = why
            continue
        if entry["name"] in taken:
            entry["name"] += "_%08x" % a
        taken.add(entry["name"])
        names[a] = entry
    return names, unnamed


def judge_agreement(asker, phase, pairs, batch=10, jobs=1):
    """PAIRS are (addr, reference, ours, summary). {addr: {"verdict", "reason"}}; a verdict the judge did not give is "unjudged"."""
    chunks = [pairs[i:i + batch] for i in range(0, len(pairs), batch)]

    def one(chunk):
        user = "\n".join("%d. reference: %s | ours: %s | our summary: %s" % (i, ref, CLASH.sub("", ours), summ)
                         for i, (_, ref, ours, summ) in enumerate(chunk, 1))
        text, why = asker.ask(phase, AGREE_SYSTEM, user, AGREE_SCHEMA)
        d = _json(text) if text else None
        got = {}
        for it in (d.get("items") if isinstance(d, dict) and isinstance(d.get("items"), list) else []):
            if isinstance(it, dict) and it.get("verdict") in VERDICTS and isinstance(it.get("index"), int):
                got[it["index"]] = {"verdict": it["verdict"], "reason": str(it.get("reason", ""))[:160]}
        return {a: got.get(i, {"verdict": "unjudged", "reason": why or "no verdict in the reply"}) for i, (a, *_) in enumerate(chunk, 1)}

    out = {}
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        for r in pool.map(one, chunks):
            out.update(r)
    return out


def judge_coherence(asker, phase, rows, edges):
    """ROWS are (addr, name, summary or None); EDGES (caller, callee). {"score": 0..1, "terminology", "verbs", "domain", "issues"} or None."""
    user = "\n".join(["Routines"] + ["- 0x%08x %s%s" % (a, n, ": " + s if s else "") for a, n, s in rows] +
                     ["", "Calls inside the group"] + ["- 0x%08x calls 0x%08x" % e for e in edges] + ([] if edges else ["- none"]))
    text, why = asker.ask(phase, COHERENCE_SYSTEM, user, COHERENCE_SCHEMA)
    d = _json(text) if text else None
    if not isinstance(d, dict) or not all(isinstance(d.get(k), int) and 1 <= d[k] <= 5 for k in ("terminology", "verbs", "domain")):
        return None
    issues = [str(i)[:200] for i in d.get("issues", [])][:8] if isinstance(d.get("issues"), list) else []
    return {"score": round((d["terminology"] + d["verbs"] + d["domain"]) / 15, 4), "terminology": d["terminology"],
            "verbs": d["verbs"], "domain": d["domain"], "issues": issues}


def _mean(xs):
    xs = list(xs)
    return round(sum(xs) / len(xs), 4) if xs else None


def _label(score):
    return min(VERDICTS, key=lambda v: abs(VERDICTS[v] - score))


def length_stats(names):
    """Characters and words per name (an address suffix from a clash is not counted)."""
    clean = [CLASH.sub("", n) for n in names]
    if not clean:
        return {"n": 0, "chars": None, "words": None, "chars_max": None, "words_max": None}
    words = [len(tokens(n)) for n in clean]
    return {"n": len(clean), "chars": _mean(len(n) for n in clean), "words": _mean(words),
            "chars_max": max(len(n) for n in clean), "words_max": max(words)}


def aggregate(items):
    """ITEMS maps a key to {judge: [score or None per run]}; each judge counts once in the mean (see the README for the spreads)."""
    per_item, judges = {}, []
    for k, by in items.items():
        means = {j: _mean(x for x in runs if x is not None) for j, runs in by.items()}
        means = {j: m for j, m in means.items() if m is not None}
        for j in by:
            if j not in judges:
                judges.append(j)
        if means:
            per_item[k] = means
    by_judge = {}
    for j in judges:
        runs = max((len(by[j]) for by in items.values() if j in by), default=0)
        by_judge[j] = {"mean": _mean(m[j] for m in per_item.values() if j in m),
                       "runs": [_mean(by[j][r] for by in items.values() if j in by and by[j][r] is not None) for r in range(runs)]}
    answered = [m["mean"] for m in by_judge.values() if m["mean"] is not None]
    run_gaps = [max(v) - min(v) for v in ([x for x in m["runs"] if x is not None] for m in by_judge.values()) if v]
    multi = [m for m in per_item.values() if len(m) > 1]
    return {"mean": _mean(_mean(m.values()) for m in per_item.values()), "by_judge": by_judge,
            "spread": round(max(answered) - min(answered), 4) if len(answered) > 1 else None,
            "run_spread": round(max(run_gaps), 4) if run_gaps else None,
            "clear_disagreement": _mean((max(m.values()) - min(m.values())) >= 2 / 3 - 1e-9 for m in multi) if multi else None,
            "item_scores": {k: _mean(m.values()) for k, m in per_item.items()}}


def _coherence_scores(asks, phase, rows, edges, jobs):
    """One coherence judgement per (judge, run): {judge: [result or None per run]}."""
    tasks = [(j, r, a) for j, runs in asks.items() for r, a in enumerate(runs)]
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        got = list(pool.map(lambda t: judge_coherence(t[2], phase, rows, edges), tasks))
    out = {j: [None] * len(runs) for j, runs in asks.items()}
    for (j, r, _), res in zip(tasks, got):
        out[j][r] = res
    return out


def _group_coherence(asks, phase, groups, jobs):
    """GROUPS are (rows, edges). {"mean", ..., "per": [(score or None, issues)]} over every judge and run."""
    items, issues = {}, []
    for i, (rows, edges) in enumerate(groups):
        res = _coherence_scores(asks, phase, rows, edges, jobs) if len(rows) >= 2 else {j: [None] * len(r) for j, r in asks.items()}
        items[i] = {j: [x["score"] if x else None for x in runs] for j, runs in res.items()}
        found = []
        for runs in res.values():
            for x in runs:
                for t in (x["issues"] if x else []):
                    if t not in found:
                        found.append(t)
        issues.append(found[:4])
    agg = aggregate(items)
    return agg, [(agg["item_scores"].get(i), issues[i]) for i in range(len(groups))]


def evaluate(image, client_factory, sample=100, size=16, window=0x4000, min_held=3, threshold=65, cap=5.0, jobs=4, cache_dir=None,
             model="luna", judge_models=("opus", "sol"), judge_runs=2, modes=("cluster",), regs=None, max_lines=400, group_lines=60,
             price_in=None, price_out=None, dry_run=False, budget=None):
    """One namer against SGI's names, judged by a panel that leaves the namer out of it. The report is for this namer alone."""
    regs = regs or context.Regs()
    model = ln.resolve_model(model)
    judges = [j for j in dict.fromkeys(ln.resolve_model(j) for j in judge_models) if j != model]
    if not judges:
        raise EvalError("no judge left: %s may not judge its own names" % model)
    price = ln.prices(model, price_in, price_out)
    jprice = {j: ln.prices(j, None, None) for j in judges}
    ref = {a: r.entry["chips_name"] for a, r in image.routines.items()
           if r.entry.get("chips_name") and (r.entry.get("name_confidence") or 0) >= threshold}
    chosen = pick_clusters(context.clusters(image, size, window), set(ref), sample, min_held)
    if not chosen:
        raise EvalError("no group of %d or more routines with a confident reference name; lower --min-held" % min_held)
    held = sorted(a for g in chosen for a in g if a in ref)
    blind = image.blind(set(held))
    todo = [sorted(a for a in g if blind.needs_name(blind.routines[a], threshold)) for g in chosen]
    named = sorted(a for g in todo for a in g)
    refnames = {ref[a] for a in held}
    for a in named if "routine" in modes else []:
        hit = leaks(ln.build_prompt(blind, blind.routines[a], regs, max_lines)[1], refnames)
        if hit:
            raise EvalError("reference name %s is in the prompt for 0x%08x" % (", ".join(sorted(hit)), a))
    for g in todo if "cluster" in modes else []:
        hit = leaks(group_prompt(blind, g, regs, group_lines)[1], refnames) if g else set()
        if hit:
            raise EvalError("reference name %s is in a group prompt (first routine 0x%08x)" % (", ".join(sorted(hit)), g[0]))
    sample_info = {"clusters": [{"first": "0x%08x" % g[0], "size": len(g), "held_out": len([a for a in g if a in ref])} for g in chosen],
                   "routines_named": len(named), "held_out": len(held), "threshold": threshold, "cluster_size": size, "window": window}
    if dry_run:
        single = sum(ln.est_tokens(*ln.build_prompt(blind, blind.routines[a], regs, max_lines)) for a in named) if "routine" in modes else 0
        group = sum(ln.est_tokens(*group_prompt(blind, g, regs, group_lines)) for g in todo if g) if "cluster" in modes else 0
        sample_info["estimated_input_tokens"] = {"routine": single, "cluster": group}
        return {"sample": sample_info}

    budget = budget or ln.Budget(cap)
    cache = ln.Cache(cache_dir)
    namer = client_factory(model)
    ph = {k: Phase(k) for k in ("name_routine", "name_cluster", "judge_agreement", "judge_coherence", "judge_reference")}
    asks = {j: [Asker(client_factory(j), j, jprice[j], budget, cache, JUDGE_OUTPUT, run=r) for r in range(judge_runs)] for j in judges}
    names, why = {}, {}       # mode -> {addr: entry}, mode -> {addr: why not named}
    if "routine" in modes:
        res = ln.run(blind, namer, model, cap, jobs, cache_dir, threshold, regs, set(named), None, max_lines, NAME_OUTPUT, price_in,
                     price_out, budget)
        why["routine"] = res.unnamed
        ph["name_routine"].add(res.calls, res.cached, res.tokens_in, res.tokens_out, ln.cost(price, res.tokens_in, res.tokens_out),
                               res.seconds)
        names["routine"] = res.names
    if "cluster" in modes:
        g_ask = Asker(namer, model, price, budget, cache, GROUP_OUTPUT)
        taken = {e["rust_name"] for a, e in blind.entries.items() if a not in set(named)}
        got, why["cluster"] = {}, {}
        with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
            for n, u in pool.map(lambda g: name_group(blind, g_ask, ph["name_cluster"], g, regs, group_lines, set(taken)) if g else ({}, {}), todo):
                got.update(n)
                why["cluster"].update(u)
        names["cluster"] = got
    edges = {i: [(a, c) for a in g for c in blind.routines[a].callees() if c in set(g) and c != a] for i, g in enumerate(chosen)}

    report = {"schema": 2, "image": image.name, "models": {"naming": model, "judges": judges, "judge_runs": judge_runs},
              "sample": sample_info, "modes": {}}
    for mode, got in names.items():
        pairs = [(a, ref[a], got[a]["name"], got[a]["summary"]) for a in held if a in got]
        verdicts = {}      # (judge, run) -> {addr: {"verdict", "reason"}}
        tasks = [(j, r) for j in judges for r in range(judge_runs)]
        with ThreadPoolExecutor(max_workers=max(1, min(jobs, len(tasks)))) as pool:
            for (j, r), v in zip(tasks, pool.map(lambda t: judge_agreement(asks[t[0]][t[1]], ph["judge_agreement"], pairs), tasks)):
                verdicts[(j, r)] = v
        items = {a: {j: [VERDICTS.get(verdicts[(j, r)][a]["verdict"]) for r in range(judge_runs)] for j in judges} for a, *_ in pairs}
        agg = aggregate(items)
        rows = []
        for a, r, o, s in pairs:
            score = agg["item_scores"].get(a)
            if score is None:
                continue
            reasons = [verdicts[(j, k)][a]["reason"] for j in judges for k in range(judge_runs) if verdicts[(j, k)][a]["verdict"] != "unjudged"]
            rows.append({"address": "0x%08x" % a, "reference": r, "ours": CLASH.sub("", o), "summary": s, "score": score,
                         "verdict": _label(score), "scores": items[a], "reason": reasons[0] if reasons else "",
                         "lexical": round(lexical(r, o), 4), "_addr": a})
        coh, percoh = _group_coherence(asks, ph["judge_coherence"],
                                       [([(a, got[a]["name"], got[a]["summary"]) for a in g if a in got and a in ref], edges[i])
                                        for i, g in enumerate(chosen)], jobs)
        per = []
        for i, g in enumerate(chosen):
            mine = [x for x in rows if x["_addr"] in g]
            per.append({"cluster": i, "first": "0x%08x" % g[0], "n": len(mine), "judge": _mean(x["score"] for x in mine),
                        "lexical": _mean(x["lexical"] for x in mine), "coherence": percoh[i][0], "issues": percoh[i][1]})
        order = sorted(rows, key=lambda x: (-x["score"], -x["lexical"], x["_addr"]))
        strip = lambda xs: [{k: v for k, v in x.items() if k != "_addr"} for x in xs]
        calls = ph["name_" + mode]
        report["modes"][mode] = {
            "agreement": {"n": len(rows), "judge": agg["mean"], "lexical": _mean(x["lexical"] for x in rows),
                          "runs": judge_runs, "by_judge": agg["by_judge"], "spread": agg["spread"], "run_spread": agg["run_spread"],
                          "clear_disagreement": agg["clear_disagreement"],
                          "verdicts": {v: sum(1 for x in rows if x["verdict"] == v) for v in VERDICTS},
                          "unjudged": len(pairs) - len(rows), "unnamed": len(held) - len(pairs)},
            "coherence": coh["mean"], "coherence_spread": coh["spread"], "coherence_run_spread": coh["run_spread"],
            "coherence_by_judge": coh["by_judge"],
            "length": length_stats(o for _, _, o, _ in pairs), "length_all": length_stats(e["name"] for e in got.values()),
            "unnamed_why": dict(collections.Counter(str(x)[:80] for x in why[mode].values())),
            "latency": {"calls": calls.calls, "seconds": round(calls.seconds, 3),
                        "mean_s": round(calls.seconds / calls.calls, 3) if calls.calls else None},
            "per_cluster": per, "examples": {"good": strip(order[:5]), "bad": strip(order[::-1][:5])}, "rows": strip(order)}
    refgroups = [([(a, ref[a], None) for a in g if a in ref], edges[i]) for i, g in enumerate(chosen)]
    rcoh, rper = _group_coherence(asks, ph["judge_reference"], refgroups, jobs)
    report["modes"]["reference"] = {
        "coherence": rcoh["mean"], "coherence_spread": rcoh["spread"], "coherence_by_judge": rcoh["by_judge"],
        "length": length_stats(ref[a] for a in held),
        "per_cluster": [{"cluster": i, "first": "0x%08x" % g[0], "n": len(refgroups[i][0]), "coherence": rper[i][0], "issues": rper[i][1]}
                        for i, g in enumerate(chosen)]}
    total = {"calls": 0, "cached": 0, "input_tokens": 0, "output_tokens": 0, "usd": 0.0, "seconds": 0.0}
    for p in ph.values():
        for k, v in p.as_dict().items():
            total[k] += v
    total["usd"], total["seconds"] = round(total["usd"], 6), round(total["seconds"], 3)
    report["usage"] = {"phases": {k: p.as_dict() for k, p in ph.items()}, "total": total, "cap_usd": cap,
                       "naming_usd": round(ph["name_routine"].usd + ph["name_cluster"].usd, 6),
                       "judging_usd": round(ph["judge_agreement"].usd + ph["judge_coherence"].usd, 6),
                       "reference_usd": round(ph["judge_reference"].usd, 6),
                       "prices_usd_per_million": {"naming": list(price), "judges": {j: list(jprice[j]) for j in judges}}}
    return report


def side_by_side(reports, mode, count=10):
    """COUNT held-out routines, spread evenly over the image, that every namer named: the reference and each namer's name."""
    rows = {m: {x["address"]: x for x in r["modes"][mode]["rows"]} for m, r in reports.items() if mode in r["modes"]}
    if not rows:
        return []
    common = sorted(set.intersection(*(set(v) for v in rows.values())))
    pick = sorted({i * (len(common) - 1) // (count - 1) for i in range(count)}) if len(common) > count else range(len(common))
    return [{"address": common[i], "reference": next(iter(rows.values()))[common[i]]["reference"],
             "names": {m: rows[m][common[i]]["ours"] for m in rows}} for i in pick]


def compare(image, client_factory, models, cap=5.0, ledger=None, price_in=None, price_out=None, **kw):
    """Several namers on one sample, one shared spending cap; with LEDGER the cap also counts what earlier runs recorded there."""
    models = list(dict.fromkeys(ln.resolve_model(m) for m in models))
    before = 0.0
    if ledger:
        try:
            with open(ledger) as f:
                before = float(json.load(f)["spent_usd"])
        except (OSError, ValueError, KeyError):
            before = 0.0
    budget = ln.Budget(cap, before)
    reports = {}
    for m in models:
        one = len(models) == 1
        reports[m] = evaluate(image, client_factory, model=m, cap=cap, budget=budget, price_in=price_in if one else None,
                              price_out=price_out if one else None, **kw)
        if kw.get("dry_run"):
            break
    if kw.get("dry_run"):
        return {"schema": 2, "sample": reports[models[0]]["sample"]}
    if ledger:
        os.makedirs(os.path.dirname(os.path.abspath(ledger)), exist_ok=True)
        with open(ledger, "w") as f:
            json.dump({"spent_usd": round(budget.spent, 6)}, f)
            f.write("\n")
    mode = "cluster" if all("cluster" in r["modes"] for r in reports.values()) else next(iter(next(iter(reports.values()))["modes"]))
    first = next(iter(reports.values()))
    usd = round(sum(r["usage"]["total"]["usd"] for r in reports.values()), 6)
    judges = sorted({j for r in reports.values() for j in r["models"]["judges"]})
    prices = {}
    for r in reports.values():
        prices[r["models"]["naming"]] = r["usage"]["prices_usd_per_million"]["naming"]
        prices.update(r["usage"]["prices_usd_per_million"]["judges"])
    return {"schema": 2, "image": image.name, "sample": first["sample"],
            "models": {"namers": models, "judges": judges, "judge_runs": kw.get("judge_runs", 2)},
            "cap": {"usd": cap, "basis": ln.PRICE_BASIS + ("; the cap also counts %.4f USD recorded in the ledger by earlier runs" % before if ledger else ""),
                    "prices_usd_per_million": prices, "ledger_before_usd": round(before, 6), "spent_usd": round(budget.spent, 6)},
            "namers": reports, "side_by_side": side_by_side(reports, mode), "side_by_side_mode": mode,
            "usage": {"total": {"usd": usd, "calls": sum(r["usage"]["total"]["calls"] for r in reports.values()),
                                "cached": sum(r["usage"]["total"]["cached"] for r in reports.values())}}}


def _pm(mean, spread):
    if mean is None:
        return "-"
    return "%.2f" % mean + (" +-%.2f" % (spread / 2) if spread is not None else "")


def render_table(rep):
    """One row per namer and mode: agreement (judge panel mean, +- half the judges' gap), coherence, name length, cost, latency."""
    judges = rep["models"]["judges"]
    head = ["namer", "mode", "agreement"] + ["agree " + j for j in judges] + ["lexical", "coherence", "chars", "words", "unnamed", "naming $",
                                                                             "judging $", "s/call"]
    rows = []
    for m, r in rep["namers"].items():
        for mode, d in r["modes"].items():
            if mode == "reference":
                continue
            a, ln_ = d["agreement"], d["length"]
            per = ["%.2f" % a["by_judge"][j]["mean"] if j in a["by_judge"] and a["by_judge"][j]["mean"] is not None else "-" for j in judges]
            rows.append([m, mode, _pm(a["judge"], a["spread"])] + per + ["%s" % a["lexical"], _pm(d["coherence"], d["coherence_spread"]),
                         "%s" % ln_["chars"], "%s" % ln_["words"], "%d" % a["unnamed"], "%.3f" % r["usage"]["naming_usd"],
                         "%.3f" % r["usage"]["judging_usd"], "%s" % d["latency"]["mean_s"]])
    ref = next(iter(rep["namers"].values()))["modes"]["reference"]
    rows.append(["SGI's names", "-", "-"] + ["-"] * len(judges) + ["-", _pm(ref["coherence"], ref["coherence_spread"]), "%s" % ref["length"]["chars"],
                 "%s" % ref["length"]["words"], "-", "-", "-", "-"])
    w = [max(len(str(x[i])) for x in [head] + rows) for i in range(len(head))]
    return "\n".join("  ".join(str(c).ljust(w[i]) for i, c in enumerate(row)).rstrip() for row in [head] + rows)


def render(rep):
    s = rep["sample"]
    out = ["image %s: %d routines named in %d clusters, %d held out against SGI's names" %
           (rep.get("image", "?"), s["routines_named"], len(s["clusters"]), s["held_out"])]
    if "namers" not in rep:
        est = s.get("estimated_input_tokens")
        if est:
            out.append("estimated input tokens for naming (2.5 characters each): routine mode %d, cluster mode %d" % (est["routine"], est["cluster"]))
        return "\n".join(out)
    out += ["namers %s; judges %s, each run %d times (a namer is never in its own panel)" %
            (", ".join(rep["models"]["namers"]), ", ".join(rep["models"]["judges"]), rep["models"]["judge_runs"]), "", render_table(rep), ""]
    for m, r in rep["namers"].items():
        for mode, d in r["modes"].items():
            if mode == "reference":
                continue
            a = d["agreement"]
            out.append("%s, %s mode: agreement %s, lexical %s over %d (verdicts %s; %d unjudged, %d unnamed); run spread %s, clear disagreement %s; coherence %s" %
                       (m, mode, a["judge"], a["lexical"], a["n"], a["verdicts"], a["unjudged"], a["unnamed"], a["run_spread"],
                        a["clear_disagreement"], d["coherence"]))
            out.append("  by judge: " + ", ".join("%s %s" % (j, v["mean"]) for j, v in a["by_judge"].items()))
            if d["unnamed_why"]:
                out.append("  not named: " + "; ".join("%d x %s" % (n, w) for w, n in d["unnamed_why"].items()))
            for p in d["per_cluster"]:
                out.append("  cluster %d at %s: n %d, judge %s, lexical %s, coherence %s%s" %
                           (p["cluster"], p["first"], p["n"], p["judge"], p["lexical"], p["coherence"],
                            "; " + " / ".join(p["issues"][:2]) if p["issues"] else ""))
            for kind in ("good", "bad"):
                for x in d["examples"][kind]:
                    out.append("  %s: %s -> %s (%s; %s)" % (kind, x["reference"], x["ours"], x["verdict"], x["reason"]))
    if rep.get("side_by_side"):
        names = rep["models"]["namers"]
        out += ["", "side by side (%s mode)" % rep["side_by_side_mode"], "  ".join(["SGI"] + names)]
        for x in rep["side_by_side"]:
            out.append("  ".join([x["reference"]] + [x["names"][m] for m in names]))
    c = rep["cap"]
    out.append("%d calls (%d cached), %.4f USD this run, %.4f USD counted against the %.2f USD cap" %
               (rep["usage"]["total"]["calls"], rep["usage"]["total"]["cached"], rep["usage"]["total"]["usd"], c["spent_usd"], c["usd"]))
    out.append("cap basis: " + c["basis"])
    return "\n".join(out)


def main(argv=None, client_factory=None):
    ap = argparse.ArgumentParser(prog="llmnames.py eval", description=__doc__.split("\n")[0])
    ap.add_argument("lifted", help="a lifter output directory (manifest.json and routines/)")
    ap.add_argument("-o", "--out", help="the report (default: LIFTED/eval.llm.json)")
    ap.add_argument("--models", default="luna", help="the naming models, comma-separated: luna, terra, sol, haiku, sonnet, opus or names (default luna)")
    ap.add_argument("--judges", default="opus,sol", help="the judging panel; a namer is left out of its own (default opus,sol)")
    ap.add_argument("--judge-runs", type=int, default=2, help="each judge answers every question this many times (default 2)")
    ap.add_argument("--modes", default="cluster", help="cluster, routine or both (default cluster)")
    ap.add_argument("--sample", type=int, default=100, help="routines to name, in whole clusters (default 100)")
    ap.add_argument("--cluster-size", type=int, default=16, help="at most this many routines to a cluster (default 16)")
    ap.add_argument("--window", type=lambda x: int(x, 0), default=0x4000, help="a cluster stays within this many bytes of its first routine")
    ap.add_argument("--min-held", type=int, default=3, help="a cluster needs this many routines with a confident SGI name (default 3)")
    ap.add_argument("--threshold", type=int, default=65)
    ap.add_argument("--cap", type=float, default=5.0, help="hard spending cap in USD over every call of the run (default 5)")
    ap.add_argument("--ledger", help="a file that keeps the total spent across runs; the cap then covers the total")
    ap.add_argument("--price-in", type=float, help="USD per million input tokens, for a single namer with no built-in price")
    ap.add_argument("--price-out", type=float)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--regs")
    ap.add_argument("--cache")
    ap.add_argument("--max-lines", type=int, default=400)
    ap.add_argument("--cluster-lines", type=int, default=60, help="lines of each routine shown in a cluster prompt (default 60)")
    ap.add_argument("--dry-run", action="store_true", help="choose the sample, check the prompts for the reference and send nothing")
    a = ap.parse_args(argv)
    try:
        image = context.Image(a.lifted)
        regs_path = a.regs or os.path.join(os.path.dirname(os.path.abspath(__file__)), "regs", image.name + ".json")
        regs = context.Regs.load(regs_path if os.path.exists(regs_path) else None)
        out = a.out or os.path.join(a.lifted, "eval.llm.json")
        cache_dir = a.cache or os.path.join(os.path.dirname(os.path.abspath(out)), "llm-cache")
        modes = tuple(m for m in a.modes.split(",") if m)
        if not modes or any(m not in ("routine", "cluster") for m in modes):
            raise ln.UsageError("--modes is routine, cluster or both")
        models = [m for m in a.models.split(",") if m]
        if not models:
            raise ln.UsageError("--models names at least one model")
        if not a.dry_run and client_factory is None:
            client_factory = cl.secret-storeClient
        rep = compare(image, client_factory, models, cap=a.cap, ledger=a.ledger, price_in=a.price_in, price_out=a.price_out,
                      sample=a.sample, size=a.cluster_size, window=a.window, min_held=a.min_held, threshold=a.threshold,
                      jobs=min(max(a.jobs, 1), 8), cache_dir=cache_dir, judge_models=[j for j in a.judges.split(",") if j],
                      judge_runs=max(a.judge_runs, 1), modes=modes, regs=regs, max_lines=a.max_lines, group_lines=a.cluster_lines,
                      dry_run=a.dry_run)
    except (ln.UsageError, EvalError, cl.ApiError, OSError, ValueError) as e:
        print("error: %s" % e, file=sys.stderr)
        return 2
    rep["image"] = image.name
    if not a.dry_run:
        with open(out, "w") as f:
            json.dump(rep, f, indent=1)
            f.write("\n")
    print(render(rep))
    if a.dry_run:
        print("no reference name is in any prompt; nothing sent")
    return 0


if __name__ == "__main__":
    sys.exit(main())
