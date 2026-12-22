"""Offline tests for the evaluation mode: a fake client answers the naming, cluster naming and judge calls."""
import contextlib
import io
import json
import os
import re
import tempfile
import threading
import unittest

import client as cl
import context
import evalnames
import llmnames
from test_llmnames import make_image, read

OPUS, SOL, TERRA, LUNA = "claude-opus-5-6", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"

# two call-graph groups far apart (a serial one and a graphics one), a lone routine, and an unnamed member in each group
ROUTINES = [
    (0x81000000, "uart_init", 90, "uart_init", "    callg(g, 0x81000100, &[a0]);\n    callg(g, 0x81000200, &[a0]);\n    a0"),
    (0x81000100, "uart_putc", 90, "uart_putc", "    st32(0xbf390008, a0);\n    a0"),
    (0x81000200, "uart_getc", 90, "uart_getc", "    ld32(0xbf390000)"),
    (0x81000300, "fn_81000300", None, None, "    callg(g, 0x81000100, &[a0]);\n    0"),
    (0x82000000, "gfx_clear", 90, "gfxClear", "    callg(g, 0x82000100, &[a0]);\n    callg(g, 0x82000200, &[a0]);\n    a0"),
    (0x82000100, "gfx_putpixel", 90, "gfx_putpixel", "    st32(0xb4000038, a0);\n    a0"),
    (0x82000200, "fn_82000200", None, None, "    st32(0xb4000038, 2);\n    a0"),
    (0x83000000, "lonely", 90, "lonely", "    a0"),
]
SINGLE = {0x81000000: "serial_port_setup", 0x81000100: "write_byte_to_uart", 0x81000200: "uart_getc",
          0x81000300: "send_char", 0x82000000: "draw_clear", 0x82000100: "put_pixel", 0x82000200: "gfx_helper"}
GROUP = {0x81000000: "uart_init", 0x81000100: "uart_putc", 0x81000200: "uart_getc", 0x81000300: "uart_puts",
         0x82000000: "gfx_clear", 0x82000100: "gfx_putpixel", 0x82000200: "gfx_flush"}


def hexaddr(text):
    return int(text.split("address: ")[1].split()[0], 16)


class FakeEval:
    """One client for every kind of call; answers from tables, records each prompt by kind."""

    def __init__(self, single=None, group=None, in_tok=100, out_tok=20, bad_judge=False, verdicts=None, coherence=None):
        self.single, self.group = single or SINGLE, group or GROUP
        self.prompts = {"single": [], "group": [], "agree": [], "coherence": []}
        self.in_tok, self.out_tok, self.bad_judge = in_tok, out_tok, bad_judge
        self.verdicts, self.coh = verdicts or {}, coherence or {}     # judge model -> forced verdict / forced coherence score
        self.calls = []                                               # (model, kind)
        self.lock = threading.Lock()

    def as_model(self, model):
        fake = self

        class Client:
            def complete(self, system, user, schema, max_output):
                return fake.complete(system, user, schema, max_output, model)
        return Client()

    def complete(self, system, user, schema, max_output, model=None):
        if "compare two names" in system:
            kind, text = "agree", self.agree(user, model)
        elif "reads coherently" in system:
            kind, text = "coherence", self.coherence(user, model)
        elif "name them together" in system:
            kind, text = "group", self.name_group(user)
        else:
            kind = "single"
            a = hexaddr(user)
            text = json.dumps({"name": self.single[a], "summary": "does %s." % self.single[a], "params": []})
        with self.lock:
            self.prompts[kind].append(user)
            self.calls.append((model, kind))
        return cl.Reply(text, self.in_tok, self.out_tok, 0.5)

    def name_group(self, user):
        addrs = [int(x, 16) for x in re.findall(r"^address: (0x[0-9a-f]+)$", user, re.M)]
        return json.dumps({"routines": [{"address": "0x%08x" % a, "name": self.group[a], "summary": "does %s." % self.group[a],
                                         "params": []} for a in addrs]})

    def agree(self, user, model=None):
        out = []
        for m in re.finditer(r"^(\d+)\. reference: (\S+) \| ours: (\S+)", user, re.M):
            ref, ours = m.group(2), m.group(3)
            same = evalnames.tokens(ref) == evalnames.tokens(ours)
            v = "same" if same else ("related" if ref[:3] == ours[:3] else "unrelated")
            out.append({"index": int(m.group(1)), "verdict": self.verdicts.get(model, v), "reason": "r"})
        if self.bad_judge:
            return "not json"
        return json.dumps({"items": out})

    def coherence(self, user, model=None):
        low = "gfx" in user and "uart" in user
        s = self.coh.get(model, 2 if low else 5)
        return json.dumps({"terminology": s, "verbs": s, "domain": s, "issues": ["mixed domains"] if s < 5 else []})


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = os.path.join(self.tmp.name, "lifted")
        make_image(self.dir, ROUTINES)
        self.image = context.Image(self.dir)
        self.cache = os.path.join(self.tmp.name, "cache")

    def opts(self, **kw):
        o = dict(sample=7, size=8, window=0x100000, min_held=2, threshold=65, cap=5.0, jobs=2, cache_dir=self.cache,
                 model=LUNA, judge_models=(OPUS, SOL), judge_runs=2, modes=("routine", "cluster"), regs=context.Regs())
        o.update(kw)
        return o


class Lexical(unittest.TestCase):
    def test_tokens_split_snake_and_camel(self):
        self.assertEqual(evalnames.tokens("uart_putc"), ["uart", "putc"])
        self.assertEqual(evalnames.tokens("EnterInteractiveMode"), ["enter", "interactive", "mode"])
        self.assertEqual(evalnames.tokens("_main"), ["main"])
        self.assertEqual(evalnames.tokens("finit2"), ["finit2"])

    def test_scores(self):
        self.assertEqual(evalnames.lexical("uart_putc", "uart_putc"), 1.0)
        self.assertEqual(evalnames.lexical("EnterInteractiveMode", "enter_interactive_mode"), 1.0)
        self.assertEqual(evalnames.lexical("alpha", "omega"), 0.0)
        self.assertAlmostEqual(evalnames.lexical("uart_putc", "uart_write_byte"), 2 * 1 / 5)
        self.assertEqual(evalnames.lexical("init_serial", "initialise_serial"), 1.0)   # a 3-letter prefix match counts
        self.assertEqual(evalnames.lexical("a_b", "xy"), 0.0)

    def test_an_address_suffix_from_a_clash_is_ignored(self):
        self.assertEqual(evalnames.lexical("uart_putc", "uart_putc_81000100"), 1.0)


class Blind(Base):
    def test_blinding_hides_the_reference_everywhere(self):
        b = self.image.blind({0x81000100, 0x81000000})
        r = b.routines[0x81000100]
        self.assertEqual((r.rust_name, r.entry["chips_name"], r.entry["name_confidence"]), ("fn_81000100", None, None))
        self.assertTrue(b.needs_name(r, 65))
        self.assertIn("fn_81000100", b.describe(0x81000100))
        self.assertNotIn("uart_putc", b.routines[0x81000300].source + b.routines[0x81000100].source)
        self.assertNotIn("uart_putc", llmnames.build_prompt(b, b.routines[0x81000000], context.Regs(), 400)[1])
        self.assertIn("uart_putc", self.image.routines[0x81000100].source)           # the original is untouched
        self.assertEqual(b.routines[0x81000200].rust_name, "uart_getc")              # other routines keep their names

    def test_map_candidates_are_hidden(self):
        d = os.path.join(self.tmp.name, "cand")
        make_image(d, [(0x81000000, "fn_81000000", 50, "finit2", "    a0")])
        img = context.Image(d)
        self.assertIn("finit2", img.describe(0x81000000))
        self.assertNotIn("finit2", img.blind(set()).describe(0x81000000))

    def test_the_reference_name_in_other_spellings_is_a_leak(self):
        self.assertEqual(evalnames.leaks("calls gfxclear here", {"gfxClear"}), {"gfxClear"})
        self.assertEqual(evalnames.leaks("gfx_clear_all", {"gfx_clear"}), set())
        self.assertEqual(evalnames.leaks("x gfx_clear(", {"gfx_clear"}), {"gfx_clear"})


class Clusters(Base):
    def test_groups_follow_calls_and_the_address_window(self):
        self.assertEqual(context.clusters(self.image, 8, 0x100000), [[0x81000000, 0x81000100, 0x81000200, 0x81000300],
                                                                    [0x82000000, 0x82000100, 0x82000200]])
        self.assertEqual(context.clusters(self.image, 2, 0x100000)[0], [0x81000000, 0x81000100])   # size caps a group

    def test_a_narrow_window_splits_a_group(self):
        groups = context.clusters(self.image, 8, 0x200)
        self.assertEqual(groups[0], [0x81000000, 0x81000100, 0x81000200])

    def test_selection_is_spread_and_reaches_the_sample(self):
        held = {0x81000000, 0x81000100, 0x81000200, 0x82000000, 0x82000100}
        groups = context.clusters(self.image, 8, 0x100000)
        picked = evalnames.pick_clusters(groups, held, sample=3, min_held=2)
        self.assertEqual(picked, [groups[0]])
        self.assertEqual(evalnames.pick_clusters(groups, held, sample=7, min_held=2), groups)
        self.assertEqual(evalnames.pick_clusters(groups, held, sample=7, min_held=3), [groups[0]])


class Agreement(Base):
    def test_one_batch_judged_and_scored(self):
        fake = FakeEval()
        a = evalnames.Asker(fake, "claude-haiku-4-5", (1.0, 5.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 2000)
        ph = evalnames.Phase("agree")
        pairs = [(0x81000100, "uart_putc", "uart_putc", "writes a byte"), (0x82000000, "gfxClear", "wipe_screen", "clears")]
        got = evalnames.judge_agreement(a, ph, pairs, batch=10)
        self.assertEqual({k: v["verdict"] for k, v in got.items()}, {0x81000100: "same", 0x82000000: "unrelated"})
        self.assertEqual(len(fake.prompts["agree"]), 1)
        self.assertEqual(ph.calls, 1)

    def test_the_judge_sees_names_not_code_and_batches(self):
        fake = FakeEval()
        a = evalnames.Asker(fake, "claude-haiku-4-5", (1.0, 5.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 2000)
        pairs = [(0x1000 + i, "name_%d" % i, "other_%d" % i, "s") for i in range(5)]
        evalnames.judge_agreement(a, evalnames.Phase("agree"), pairs, batch=2)
        self.assertEqual(len(fake.prompts["agree"]), 3)
        self.assertNotIn("```", fake.prompts["agree"][0])

    def test_a_malformed_reply_leaves_items_unjudged(self):
        a = evalnames.Asker(FakeEval(bad_judge=True), "m", (1.0, 5.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 2000)
        got = evalnames.judge_agreement(a, evalnames.Phase("agree"), [(1, "a_b", "c_d", "s")], batch=10)
        self.assertEqual(got[1]["verdict"], "unjudged")


class GroupNaming(Base):
    def blind(self):
        return self.image.blind({0x81000000, 0x81000100, 0x81000200, 0x82000000, 0x82000100})

    def test_a_group_is_named_in_one_call_and_names_are_checked(self):
        fake = FakeEval(group={**GROUP, 0x81000100: "fn_81000100", 0x81000200: "uart_putc_x_" + "z" * 80})
        b = self.blind()
        a = evalnames.Asker(fake, "gpt-6-luna", (1.25, 10.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 8000)
        names, unnamed = evalnames.name_group(b, a, evalnames.Phase("group"), [0x81000000, 0x81000100, 0x81000200, 0x81000300],
                                              context.Regs(), 60)
        self.assertEqual(len(fake.prompts["group"]), 1)
        self.assertEqual(sorted(names), [0x81000000, 0x81000300])
        self.assertEqual(sorted(unnamed), [0x81000100, 0x81000200])

    def test_a_bare_list_reply_is_accepted(self):
        # a model that is not held to the schema (claude-*) may answer with the list alone
        class Bare:
            def complete(self, system, user, schema, max_output):
                addrs = re.findall(r"^address: (0x[0-9a-f]+)$", user, re.M)
                return cl.Reply("```json\n" + json.dumps([{"address": a, "name": "x_" + a[2:], "summary": "s", "params": []} for a in addrs]) + "\n```", 1, 1)
        a = evalnames.Asker(Bare(), "claude-haiku-5-5", (0.1, 0.5), llmnames.Budget(5.0), llmnames.Cache(self.cache), 8000)
        names, unnamed = evalnames.name_group(self.blind(), a, evalnames.Phase("group"), [0x81000000, 0x81000100], context.Regs(), 60)
        self.assertEqual((sorted(names), unnamed), ([0x81000000, 0x81000100], {}))

    def test_the_prompts_spell_out_the_reply_shape(self):
        # claude-* replies are not schema-bound, so the shape has to be in the prompt
        self.assertIn('{"routines": [{"address": "0x', evalnames.GROUP_SYSTEM)
        self.assertIn('"params": [{"index": 0, "name": "', evalnames.GROUP_SYSTEM)
        self.assertIn('{"name": "', llmnames.SYSTEM)

    def test_the_prompt_has_neighbours_calls_and_no_reference(self):
        fake = FakeEval()
        b = self.blind()
        a = evalnames.Asker(fake, "gpt-6-luna", (1.25, 10.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 8000)
        evalnames.name_group(b, a, evalnames.Phase("group"), [0x81000000, 0x81000100], context.Regs(), 60)
        p = fake.prompts["group"][0]
        self.assertIn("0x81000000 calls 0x81000100", p)
        self.assertIn("0x81000200 fn_81000200", p)            # a neighbour outside the group, blinded like the rest
        self.assertNotIn("uart_putc", p)
        self.assertEqual(evalnames.leaks(p, {"uart_putc", "uart_getc", "uart_init"}), set())

    def test_duplicate_names_in_a_group_get_the_address(self):
        fake = FakeEval(group={**GROUP, 0x81000100: "same_name", 0x81000200: "same_name"})
        a = evalnames.Asker(fake, "gpt-6-luna", (1.25, 10.0), llmnames.Budget(5.0), llmnames.Cache(self.cache), 8000)
        names, _ = evalnames.name_group(self.blind(), a, evalnames.Phase("group"), [0x81000000, 0x81000100, 0x81000200],
                                        context.Regs(), 60)
        self.assertEqual(names[0x81000100]["name"], "same_name")
        self.assertEqual(names[0x81000200]["name"], "same_name_81000200")


class Evaluate(Base):
    def run_eval(self, fake=None, **kw):
        fake = fake or FakeEval()
        rep = evalnames.evaluate(self.image, fake.as_model, **self.opts(**kw))
        return rep, fake

    def test_report_shape_and_scores(self):
        rep, fake = self.run_eval()
        self.assertEqual(rep["sample"]["held_out"], 5)
        self.assertEqual(len(rep["sample"]["clusters"]), 2)
        r, c = rep["modes"]["routine"], rep["modes"]["cluster"]
        # routine mode got uart_getc exactly right and the rest wrong; cluster mode got every held-out name right
        self.assertEqual(r["agreement"]["verdicts"]["same"], 1)
        self.assertEqual(c["agreement"]["verdicts"], {"same": 5, "similar": 0, "related": 0, "unrelated": 0})
        self.assertGreater(c["agreement"]["judge"], r["agreement"]["judge"])
        self.assertEqual(c["agreement"]["lexical"], 1.0)
        self.assertEqual(len(c["per_cluster"]), 2)
        self.assertEqual(c["per_cluster"][0]["n"], 3)
        self.assertEqual(c["examples"]["good"][0]["reference"] in ("uart_init", "uart_putc", "uart_getc", "gfxClear", "gfx_putpixel"), True)
        self.assertIn("summary", r["examples"]["bad"][0])
        self.assertEqual(rep["modes"]["reference"]["coherence"], 1.0)

    def test_nothing_about_the_reference_reaches_the_naming_model(self):
        _, fake = self.run_eval()
        refs = {"uart_init", "uart_putc", "uart_getc", "gfxClear", "gfx_clear", "gfx_putpixel"}
        for kind in ("single", "group"):
            self.assertTrue(fake.prompts[kind])
            for p in fake.prompts[kind]:
                self.assertEqual(evalnames.leaks(p, refs), set(), kind)

    def test_coherence_scores_clusters_and_catches_a_mixed_one(self):
        mixed = {**GROUP, 0x81000100: "gfx_putc"}
        rep, _ = self.run_eval(FakeEval(group=mixed))
        per = rep["modes"]["cluster"]["per_cluster"]
        self.assertEqual(per[0]["coherence"], 0.4)
        self.assertEqual(per[1]["coherence"], 1.0)
        self.assertIn("mixed domains", per[0]["issues"])

    def test_usage_is_counted_by_phase(self):
        rep, fake = self.run_eval(FakeEval(in_tok=100, out_tok=20))
        u = rep["usage"]
        self.assertEqual(u["phases"]["name_routine"]["calls"], 7)
        self.assertEqual(u["phases"]["name_cluster"]["calls"], 2)
        n = sum(p["calls"] for p in u["phases"].values())
        self.assertEqual(u["total"]["input_tokens"], 100 * n)
        self.assertEqual(u["total"]["output_tokens"], 20 * n)
        self.assertGreater(u["total"]["usd"], 0)

    def test_judging_the_reference_names_is_its_own_phase(self):
        rep, _ = self.run_eval(FakeEval(in_tok=100, out_tok=20), modes=("cluster",))
        ph = rep["usage"]["phases"]
        self.assertEqual(ph["judge_reference"]["calls"], 8)                     # two judges, two runs, two clusters
        self.assertEqual(ph["judge_coherence"]["calls"], 8)
        self.assertEqual(rep["usage"]["judging_usd"], round(ph["judge_agreement"]["usd"] + ph["judge_coherence"]["usd"], 6))
        self.assertGreater(rep["usage"]["reference_usd"], 0)

    def test_a_rerun_sends_nothing(self):
        self.run_eval()
        _, fake = self.run_eval()
        self.assertEqual(sum(len(v) for v in fake.prompts.values()), 0)

    def test_the_cap_covers_every_phase(self):
        rep, fake = self.run_eval(FakeEval(in_tok=1000, out_tok=500), cap=0.012)
        self.assertLessEqual(rep["usage"]["total"]["usd"], 0.012)
        self.assertLess(sum(len(v) for v in fake.prompts.values()), 11)

    def test_a_leak_stops_the_run_before_any_call_in_either_mode(self):
        d = os.path.join(self.tmp.name, "leak")
        rs = list(ROUTINES)
        rs[1] = (0x81000100, "uart_putc", 90, "UartPutc", "    // uartputc\n    a0")
        make_image(d, rs)
        for mode in ("routine", "cluster"):
            fake = FakeEval()
            with self.assertRaises(evalnames.EvalError, msg=mode):
                evalnames.evaluate(context.Image(d), lambda m: fake, **self.opts(modes=(mode,)))
            self.assertEqual(sum(len(v) for v in fake.prompts.values()), 0)

    def test_the_budget_is_shared_by_naming_and_judging(self):
        rep, _ = self.run_eval(FakeEval(in_tok=1000, out_tok=500), cap=0.1, jobs=1, price_in=1.25, price_out=10.0)
        self.assertGreater(rep["usage"]["phases"]["name_routine"]["calls"], 0)
        self.assertEqual(rep["usage"]["phases"]["name_cluster"]["calls"], 0)      # no room left for its worst case
        self.assertEqual(rep["modes"]["cluster"]["agreement"]["unnamed"], 5)

    def test_why_names_are_missing_is_in_the_report(self):
        class Junk(FakeEval):
            def name_group(self, user):
                return "I cannot do that"
        rep, _ = self.run_eval(Junk(), modes=("cluster",))
        c = rep["modes"]["cluster"]
        self.assertEqual(c["agreement"]["unnamed"], 5)
        self.assertEqual(c["unnamed_why"], {"reply has no routines": 7})

    def test_one_mode_only(self):
        rep, fake = self.run_eval(modes=("cluster",))
        self.assertNotIn("routine", rep["modes"])
        self.assertEqual(fake.prompts["single"], [])


class Prompts(Base):
    def blind(self):
        return self.image.blind({0x81000000, 0x81000100, 0x81000200})

    def test_both_prompts_ask_for_short_purpose_names_that_fit_the_neighbours(self):
        for text in (llmnames.SYSTEM, evalnames.GROUP_SYSTEM):
            self.assertIn("1 to 3 words", text)
            self.assertIn("purpose", text)
            self.assertIn("env_get", text)
            self.assertIn("scsi_alloc_cmd", text)
            self.assertRegex(text, "(?i)consistent with")
            self.assertRegex(text, "(?i)mechanics.*summary")

    def test_a_group_prompt_names_each_routines_callers_and_callees(self):
        _, p = evalnames.group_prompt(self.blind(), [0x81000000, 0x81000100], context.Regs(), 60)
        first = p.split("address: 0x81000000")[1].split("address: 0x81000100")[0]
        self.assertIn("0x81000200 fn_81000200", first.split("Calls outside the group")[1])
        second = p.split("address: 0x81000100")[1]
        self.assertIn("0x81000300 fn_81000300", second.split("Called from outside the group")[1])


class Length(Base):
    def test_name_length_is_reported_against_the_reference(self):
        rep, _ = self.run_eval(modes=("cluster",))
        ours = rep["modes"]["cluster"]["length"]
        self.assertEqual(ours, {"n": 5, "chars": 9.6, "words": 2.0, "chars_max": 12, "words_max": 2})
        self.assertEqual(rep["modes"]["cluster"]["length_all"]["n"], 7)
        self.assertAlmostEqual(rep["modes"]["cluster"]["length_all"]["chars"], 9.4286, places=4)
        self.assertEqual(rep["modes"]["reference"]["length"], {"n": 5, "chars": 9.4, "words": 2.0, "chars_max": 12, "words_max": 2})

    def run_eval(self, **kw):
        fake = FakeEval()
        return evalnames.evaluate(self.image, fake.as_model, **self.opts(**kw)), fake

    def test_latency_is_summed_by_phase_and_averaged_per_call(self):
        rep, _ = self.run_eval(modes=("cluster",))
        self.assertEqual(rep["usage"]["phases"]["name_cluster"]["seconds"], 1.0)           # two cluster calls at 0.5 s
        self.assertEqual(rep["modes"]["cluster"]["latency"], {"calls": 2, "seconds": 1.0, "mean_s": 0.5})


class Panel(Base):
    def run_eval(self, fake=None, **kw):
        fake = fake or FakeEval()
        opts = self.opts(modes=("cluster",))
        opts.update(kw)
        return evalnames.evaluate(self.image, fake.as_model, **opts), fake

    def test_two_judges_run_twice_and_never_see_who_named(self):
        rep, fake = self.run_eval(model=TERRA)
        for kind in ("agree", "coherence"):
            by = {m: sum(1 for mm, k in fake.calls if mm == m and k == kind) for m in (OPUS, SOL)}
            self.assertGreater(by[OPUS], 0)
            self.assertEqual(by[OPUS], by[SOL], kind)
        self.assertEqual(sum(1 for m, k in fake.calls if m == OPUS and k == "agree"), 2)       # one batch of 5 pairs, twice
        self.assertEqual(rep["modes"]["cluster"]["agreement"]["runs"], 2)
        for p in fake.prompts["agree"] + fake.prompts["coherence"]:
            for ident in (TERRA, OPUS, SOL, "terra"):
                self.assertNotIn(ident, p)

    def test_a_namer_never_judges_itself(self):
        rep, fake = self.run_eval(model=SOL)
        self.assertEqual({m for m, k in fake.calls if k in ("agree", "coherence")}, {OPUS})
        self.assertEqual(rep["models"]["judges"], [OPUS])
        self.assertEqual(list(rep["modes"]["cluster"]["agreement"]["by_judge"]), [OPUS])
        self.assertIsNone(rep["modes"]["cluster"]["agreement"]["spread"])

    def test_a_panel_of_only_the_namer_is_refused(self):
        with self.assertRaises(evalnames.EvalError):
            self.run_eval(model=SOL, judge_models=(SOL,))

    def test_the_mean_and_the_judges_disagreement(self):
        rep, _ = self.run_eval(FakeEval(verdicts={OPUS: "same", SOL: "unrelated"}, coherence={OPUS: 5, SOL: 3}), model=TERRA)
        a = rep["modes"]["cluster"]["agreement"]
        self.assertEqual(a["judge"], 0.5)
        self.assertEqual(a["by_judge"][OPUS]["mean"], 1.0)
        self.assertEqual(a["by_judge"][SOL]["mean"], 0.0)
        self.assertEqual(a["by_judge"][OPUS]["runs"], [1.0, 1.0])
        self.assertEqual((a["spread"], a["run_spread"], a["clear_disagreement"]), (1.0, 0.0, 1.0))
        c = rep["modes"]["cluster"]
        self.assertEqual(c["coherence"], round((1.0 + 0.6) / 2, 4))
        self.assertEqual(c["coherence_spread"], 0.4)

    def test_the_second_run_is_a_new_call_and_a_rerun_is_free(self):
        rep, fake = self.run_eval(model=TERRA)
        self.assertEqual(rep["usage"]["phases"]["judge_agreement"]["calls"], 4)       # two judges, two runs, one batch
        _, fake2 = self.run_eval(model=TERRA)
        self.assertEqual(sum(len(v) for v in fake2.prompts.values()), 0)


class Cluster(Base):
    def test_cluster_is_the_default_mode(self):
        fake = FakeEval()
        with contextlib.redirect_stdout(io.StringIO()):
            rc = llmnames.main(["eval", self.dir, "-o", os.path.join(self.tmp.name, "e.json"), "--cache", self.cache, "--sample", "7",
                                "--cluster-size", "8", "--min-held", "2", "--window", "0x100000"], client_factory=fake.as_model)
        self.assertEqual(rc, 0)
        self.assertEqual(fake.prompts["single"], [])
        self.assertTrue(fake.prompts["group"])


class Compare(Base):
    def compare(self, fake=None, models=(TERRA, SOL, LUNA), **kw):
        fake = fake or FakeEval()
        opts = self.opts(modes=("cluster",))
        opts.pop("model")
        opts.update(kw)
        return evalnames.compare(self.image, fake.as_model, models=models, **opts), fake

    def test_namers_share_a_report_and_the_side_by_side(self):
        rep, _ = self.compare()
        self.assertEqual(list(rep["namers"]), [TERRA, SOL, LUNA])
        self.assertEqual(rep["namers"][SOL]["models"]["judges"], [OPUS])
        self.assertEqual(rep["namers"][TERRA]["models"]["judges"], [OPUS, SOL])
        rows = rep["side_by_side"]
        self.assertEqual(len(rows), 5)                                    # ten at most; five routines were held out
        self.assertEqual(set(rows[0]["names"]), {TERRA, SOL, LUNA})
        self.assertIn("reference", rows[0])
        self.assertEqual(rep["usage"]["total"]["usd"], round(sum(n["usage"]["total"]["usd"] for n in rep["namers"].values()), 6))

    def test_ten_examples_are_spread_over_the_held_out_routines(self):
        rep, _ = self.compare()
        addrs = [r["address"] for r in rep["side_by_side"]]
        self.assertEqual(addrs, sorted(addrs))
        self.assertEqual(len(set(addrs)), len(addrs))

    def test_the_table_has_one_agreement_column_per_judge_and_a_dash_for_a_namer_that_is_one(self):
        rep, _ = self.compare()
        lines = evalnames.render_table(rep).splitlines()
        self.assertIn("agree " + OPUS, lines[0])
        self.assertIn("agree " + SOL, lines[0])
        sol = next(l for l in lines if l.startswith(SOL)).split()
        self.assertEqual(sol[sol.index("cluster") + 2:sol.index("cluster") + 4].count("-"), 1)   # no column of its own to judge in

    def test_the_cap_basis_and_prices_are_reported(self):
        rep, _ = self.compare()
        self.assertEqual(rep["cap"]["usd"], 5.0)
        self.assertIn("list prices", rep["cap"]["basis"])
        self.assertEqual(rep["cap"]["prices_usd_per_million"][SOL], [2.0, 10.0])

    def test_a_ledger_carries_the_spend_into_the_next_run(self):
        ledger = os.path.join(self.tmp.name, "ledger.json")
        first, _ = self.compare(models=(LUNA,), ledger=ledger, cap=5.0)
        spent = json.loads(read(ledger))["spent_usd"]
        self.assertAlmostEqual(spent, first["usage"]["total"]["usd"], places=6)
        self.assertGreater(spent, 0)
        second, fake = self.compare(models=(TERRA,), ledger=ledger, cap=spent + 1e-9, cache_dir=os.path.join(self.tmp.name, "other"))
        self.assertEqual(second["usage"]["total"]["usd"], 0)
        self.assertEqual(fake.prompts["group"], [])
        self.assertEqual(json.loads(read(ledger))["spent_usd"], spent)


class Cli(Base):
    def test_eval_through_llmnames(self):
        out = os.path.join(self.tmp.name, "eval.json")
        fake = FakeEval()
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = llmnames.main(["eval", self.dir, "-o", out, "--cache", self.cache, "--sample", "7", "--cluster-size", "8",
                                "--min-held", "2", "--window", "0x100000"], client_factory=lambda model: fake)
        self.assertEqual(rc, 0)
        doc = json.loads(read(out))
        self.assertEqual(doc["image"], "o2")
        self.assertIn("cluster", buf.getvalue())

    def test_dry_run_sends_nothing_and_checks_for_leaks(self):
        fake = FakeEval()
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = llmnames.main(["eval", self.dir, "--dry-run", "--cache", self.cache, "--sample", "7", "--cluster-size", "8",
                                "--min-held", "2", "--window", "0x100000"], client_factory=lambda model: fake)
        self.assertEqual(rc, 0)
        self.assertEqual(sum(len(v) for v in fake.prompts.values()), 0)
        self.assertIn("held out", buf.getvalue())
        self.assertIn("estimated input tokens", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
