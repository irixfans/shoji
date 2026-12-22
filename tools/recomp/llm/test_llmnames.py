"""Offline tests: a fake client stands in for the gateway, and a local HTTP server for the wire format."""
import contextlib
import http.server
import io
import json
import os
import random
import re
import subprocess
import tempfile
import threading
import time
import unittest

import client as cl
import context
import llmnames

RS = """use crate::abi::*;
use crate::dispatch::*;
use crate::rt::*;

#[allow(unused_assignments)]
pub unsafe fn {name}(g: &mut Regs, a0: u32) -> u32 {{
{body}
}}

pub unsafe fn h_{hex}(g: &mut Regs) {{
    let v = {name}(g, g.r[4] as u32);
    g.r[2] = sx32(v);
}}
"""


def entry(addr, name, conf=None, chips=None, args=1):
    return {"address": "0x%08x" % addr, "size": 32, "insns": 8, "rust_name": name, "chips_name": chips,
            "name_confidence": conf, "status": "lifted", "tier": 2, "lines": 5, "module": "routines/%s.rs" % name,
            "entry": "h_%08x" % addr, "args": args, "returns_value": True}


def make_image(d, routines):
    os.makedirs(os.path.join(d, "routines"))
    ents, side = [], {}
    for addr, name, conf, chips, body in routines:
        ents.append(entry(addr, name, conf, chips))
        with open(os.path.join(d, "routines", name + ".rs"), "w") as f:
            f.write(RS.format(name=name, hex="%08x" % addr, body=body))
        if chips and conf < 65:
            side[name] = {"address": "0x%08x" % addr, "candidate": chips, "confidence": conf, "grade": "inferred", "aliases": []}
    ents.append({"address": "0x81009000", "size": 4, "insns": 1, "rust_name": "fn_81009000", "chips_name": None,
                 "name_confidence": None, "status": "declined", "reason": "irreducible"})
    with open(os.path.join(d, "manifest.json"), "w") as f:
        json.dump({"schema": 1, "image": {"name": "o2"}, "coverage": {}, "routines": ents}, f)
    with open(os.path.join(d, "names.sidecar.json"), "w") as f:
        json.dump(side, f)


ROUTINES = [
    (0x81000000, "fn_81000000", None, None, "    callg(g, 0x81000100, &[a0]);\n    callg(g, 0x81000200, &[a0]);\n    a0"),
    (0x81000100, "fn_81000100", 50, "finit2", "    st32(0xb4000038, 1);\n    ld32(0xbf3a0a07)"),
    (0x81000200, "uart_putc", 90, "uart_putc", "    st32(0xbf390008, a0);\n    a0"),
    (0x81000300, "fn_81000300", None, None, "    callg(g, 0x81000100, &[a0]);\n    0"),
]


def reply(name, params=()):
    return json.dumps({"name": name, "summary": "does %s." % name, "params": list(params)})


class Fake:
    """Answers each routine with a name from its address; counts calls and token use."""

    def __init__(self, fail=(), delay=False, in_tok=100, out_tok=20):
        self.calls, self.prompts = 0, []
        self.fail, self.delay, self.in_tok, self.out_tok = set(fail), delay, in_tok, out_tok
        self.lock = threading.Lock()

    def complete(self, system, user, schema, max_output):
        with self.lock:
            self.calls += 1
            self.prompts.append((system, user))
        if self.delay:
            time.sleep(random.random() * 0.02)
        addr = user.split("address: ")[1].split()[0]
        if addr in self.fail:
            raise cl.ApiError("HTTP 400: nope")
        return cl.Reply(reply("named_%s" % addr[2:], [{"index": 0, "name": "count", "type": "u32"}]), self.in_tok, self.out_tok)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = os.path.join(self.tmp.name, "lifted")
        make_image(self.dir, ROUTINES)
        self.image = context.Image(self.dir)
        self.regs = context.Regs([{"start": "0x14000038", "size": "8", "name": "CRIME_TIMER"},
                                  {"start": "0x1f3a0000", "size": "0x10000", "name": "MACE_RTC"}])
        self.cache = os.path.join(self.tmp.name, "cache")

    def run_names(self, client, **kw):
        args = dict(model="gpt-6-luna", cap=20.0, jobs=3, cache_dir=self.cache, threshold=65, regs=self.regs)
        args.update(kw)
        return llmnames.run(self.image, client, **args)


class Prompt(Base):
    def test_shape(self):
        system, user = llmnames.build_prompt(self.image, self.image.routines[0x81000100], self.regs, 400)
        self.assertIn("snake_case", system)
        self.assertIn("address: 0x81000100", user)
        self.assertIn("map candidate `finit2`, confidence 50", user)
        self.assertIn("st32(0xb4000038, 1);", user)            # the lifted code itself
        self.assertNotIn("use crate::", user)                  # module boilerplate and the register-file wrapper are cut
        self.assertNotIn("h_81000100", user)
        self.assertIn("0xb4000038 = CRIME_TIMER", user)        # registers it touches, named
        self.assertIn("0xbf3a0a07 = MACE_RTC+0xa07", user)
        self.assertIn("0x81000000 fn_81000000", user.split("Callers")[1].split("Callees")[0])
        self.assertIn("0x81000300 fn_81000300", user.split("Callers")[1].split("Callees")[0])

    def test_callees_carry_current_names(self):
        _, user = llmnames.build_prompt(self.image, self.image.routines[0x81000000], self.regs, 400)
        callees = user.split("Callees")[1]
        self.assertIn("0x81000200 uart_putc", callees)
        self.assertIn("0x81000100 fn_81000100 (map candidate `finit2`", callees)

    def test_applied_names_replace_neutral_ones(self):
        self.image.applied = {0x81000100: "crime_timer_init"}
        _, user = llmnames.build_prompt(self.image, self.image.routines[0x81000000], self.regs, 400)
        self.assertIn("0x81000100 crime_timer_init", user)

    def test_long_routines_are_cut(self):
        d = os.path.join(self.tmp.name, "long")
        make_image(d, [(0x81000000, "fn_81000000", None, None, "\n".join("    st32(0x1, %d);" % i for i in range(50)))])
        img = context.Image(d)
        _, user = llmnames.build_prompt(img, img.routines[0x81000000], self.regs, 10)
        self.assertIn("st32(0x1, 8);", user)
        self.assertNotIn("st32(0x1, 9);", user)
        self.assertIn("more lines not shown", user)


class Models(Base):
    def test_aliases_name_the_gateways_latest_models(self):
        want = {"luna": "gpt-6-luna", "terra": "gpt-6.1-terra", "sol": "gpt-6.2-sol", "haiku": "claude-haiku-5-5",
                "sonnet": "claude-sonnet-5-6", "opus": "claude-opus-5-6"}
        for alias, model in want.items():
            self.assertEqual(llmnames.resolve_model(alias), model)
            self.assertIn(model, llmnames.PRICES)

    def test_list_prices_are_the_published_ones(self):
        self.assertEqual(llmnames.PRICES["gpt-6-luna"][:2], (0.10, 0.50))
        self.assertEqual(llmnames.PRICES["gpt-6.2-sol"][:2], (2.00, 10.00))
        self.assertEqual(llmnames.PRICES["claude-opus-5-6"][:2], (4.00, 20.00))
        self.assertEqual(llmnames.PRICES["claude-sonnet-5-6"][:2], (2.00, 10.00))
        self.assertEqual(llmnames.PRICES["claude-haiku-5-5"][:2], (0.10, 0.50))
        self.assertEqual(llmnames.prices("sol", None, None), (2.00, 10.00))

    def test_a_prompt_past_the_short_price_limit_is_refused_not_underpriced(self):
        self.assertTrue(llmnames.past_short_price("claude-haiku-5-5", 100001))
        self.assertFalse(llmnames.past_short_price("claude-haiku-5-5", 100000))
        self.assertFalse(llmnames.past_short_price("claude-opus-5-6", 900000))
        self.assertTrue(llmnames.past_short_price("gpt-6.2-sol", 272001))
        d = os.path.join(self.tmp.name, "huge")
        make_image(d, [(0x81000000, "fn_81000000", None, None, "\n".join("    st32(0x1, %d);" % i for i in range(300)))])
        fake = Fake()
        res = llmnames.run(context.Image(d), fake, "claude-haiku-5-5", 20.0, 1, self.cache, max_lines=400,
                           price_in=0.1, price_out=0.5)
        self.assertEqual(fake.calls, 1)     # a small prompt goes through
        llmnames.MAX_PROMPT["claude-haiku-5-5"] = 10
        self.addCleanup(llmnames.MAX_PROMPT.__setitem__, "claude-haiku-5-5", 100000)
        res = llmnames.run(context.Image(d), fake, "claude-haiku-5-5", 20.0, 1, os.path.join(self.tmp.name, "c2"), max_lines=400)
        self.assertEqual(fake.calls, 1)
        self.assertIn("short-price limit", res.unnamed[0x81000000])


class Selection(Base):
    def test_only_missing_or_low_confidence_names_are_asked(self):
        fake = Fake()
        self.run_names(fake)
        asked = sorted(u.split("address: ")[1].split()[0] for _, u in fake.prompts)
        self.assertEqual(asked, ["0x81000000", "0x81000100", "0x81000300"])   # not uart_putc (90), not the declined one

    def test_threshold_follows_the_flag(self):
        fake = Fake()
        self.run_names(fake, threshold=95)
        self.assertEqual(fake.calls, 4)


class Output(Base):
    def test_names_file_is_sorted_and_stable_under_concurrency(self):
        outs = []
        for _ in range(3):
            shutil_rm(self.cache)
            res = self.run_names(Fake(delay=True))
            path = os.path.join(self.tmp.name, "names.json")
            llmnames.write_names(path, res, self.image.name, "gpt-6-luna")
            outs.append(read(path))
        self.assertEqual(outs[0], outs[1])
        self.assertEqual(outs[1], outs[2])
        doc = json.loads(outs[0])
        self.assertEqual(doc["schema"], 1)
        self.assertEqual(list(doc["names"]), ["0x81000000", "0x81000100", "0x81000300"])
        e = doc["names"]["0x81000100"]
        self.assertEqual((e["name"], e["params"]), ("named_81000100", [{"index": 0, "name": "count", "type": "u32"}]))
        self.assertTrue(e["summary"])

    def test_clashing_names_get_the_address(self):
        class Same(Fake):
            def complete(self, system, user, schema, max_output):
                super().complete(system, user, schema, max_output)
                return cl.Reply(reply("uart_putc"), 10, 5)         # also the name a confident routine already has
        res = self.run_names(Same())
        self.assertEqual(res.names[0x81000000]["name"], "uart_putc_81000000")
        self.assertEqual(res.names[0x81000100]["name"], "uart_putc_81000100")

    def test_bad_names_and_params_are_dropped(self):
        class Bad(Fake):
            def complete(self, system, user, schema, max_output):
                super().complete(system, user, schema, max_output)
                if "address: 0x81000000" in user:
                    return cl.Reply(reply("Not Snake"), 10, 5)
                if "address: 0x81000100" in user:
                    return cl.Reply(reply("fn", [{"index": 0, "name": "match", "type": "u32"}, {"index": 7, "name": "x", "type": "u8"}]), 10, 5)
                return cl.Reply("not json", 10, 5)
        res = self.run_names(Bad())
        self.assertNotIn(0x81000000, res.names)
        self.assertIn("bad name", res.unnamed[0x81000000])
        self.assertNotIn(0x81000100, res.names)                    # "fn" is too short to name anything
        self.assertIn("not json", res.unnamed[0x81000300])

    def test_params_are_checked(self):
        class P(Fake):
            def complete(self, system, user, schema, max_output):
                super().complete(system, user, schema, max_output)
                return cl.Reply(reply("set_timer", [{"index": 0, "name": "match", "type": "u32"}, {"index": 7, "name": "x", "type": "u8"}]), 10, 5)
        res = self.run_names(P())
        self.assertEqual(res.names[0x81000100]["params"], [])      # a keyword and an index past the argument count

    def test_placeholder_param_names_are_dropped(self):
        got = llmnames.check_params([{"index": 0, "name": "arg0", "type": "u32"}, {"index": 1, "name": "a1", "type": "u32"}, {"index": 2, "name": "len", "type": "u32"}], 3)
        self.assertEqual([p["name"] for p in got], ["len"])

    def test_params_come_back_in_argument_order(self):
        self.assertEqual([p["index"] for p in llmnames.check_params([{"index": 1, "name": "b", "type": "u8"}, {"index": 2, "name": "c", "type": "u8"}, {"index": 0, "name": "a", "type": "u8"}], 3)], [0, 1, 2])

    def test_a_failed_call_is_recorded_and_not_retried(self):
        fake = Fake(fail=["0x81000100"])
        res = self.run_names(fake)
        self.assertEqual(fake.calls, 3)
        self.assertIn("HTTP 400", res.unnamed[0x81000100])
        self.assertEqual(sorted(res.names), [0x81000000, 0x81000300])


class Cache(Base):
    def test_rerun_costs_nothing(self):
        a, b = Fake(), Fake()
        first = self.run_names(a)
        second = self.run_names(b)
        self.assertEqual((a.calls, b.calls), (3, 0))
        self.assertEqual(second.names, first.names)
        self.assertEqual(second.spent, 0.0)
        self.assertEqual(second.cached, 3)

    def test_a_changed_routine_or_model_misses(self):
        self.run_names(Fake())
        with open(os.path.join(self.dir, "routines", "fn_81000300.rs"), "a") as f:
            f.write("// changed\n")
        self.image = context.Image(self.dir)
        c = Fake()
        self.run_names(c)
        self.assertEqual(c.calls, 1)
        d = Fake()
        self.run_names(d, model="claude-haiku-4-5")
        self.assertEqual(d.calls, 3)

    def test_naming_a_routine_keeps_its_hash(self):
        r = self.image.routines[0x81000300]
        h = r.content_hash()
        r.source = r.source.replace("fn_81000300", "renamed")
        r.rust_name = "renamed"
        self.assertEqual(r.content_hash(), h)

    def test_failures_are_not_cached(self):
        self.run_names(Fake(fail=["0x81000100"]))
        c = Fake()
        self.run_names(c)
        self.assertEqual(c.calls, 1)


class Cap(Base):
    def test_spending_never_passes_the_cap(self):
        fake = Fake(in_tok=1000, out_tok=500)
        # at 1.25/10 per million: one routine costs 0.00625 actual, and the worst case 3x that is reserved first
        res = self.run_names(fake, cap=0.014, jobs=1, max_output=500, price_in=1.25, price_out=10.0)
        self.assertLessEqual(res.spent, 0.014)
        self.assertLess(fake.calls, 3)
        self.assertGreaterEqual(fake.calls, 1)
        skipped = [a for a, why in res.unnamed.items() if why == "spending cap reached"]
        self.assertEqual(len(skipped) + fake.calls, 3)
        self.assertEqual(skipped, sorted(skipped))
        self.assertTrue(all(a > max(res.names) for a in skipped))   # the later routines are the ones left out

    def test_the_cap_is_enforced_before_sending(self):
        fake = Fake()
        res = self.run_names(fake, cap=0.0)
        self.assertEqual(fake.calls, 0)
        self.assertEqual(len(res.unnamed), 3)

    def test_cached_routines_cost_nothing_under_a_tiny_cap(self):
        self.run_names(Fake())
        res = self.run_names(Fake(), cap=0.0)
        self.assertEqual(len(res.names), 3)

    def test_concurrent_reservations_hold_the_cap(self):
        fake = Fake(delay=True, in_tok=1000, out_tok=500)
        res = self.run_names(fake, cap=0.03, jobs=8, max_output=500)
        self.assertLessEqual(res.spent, 0.03)

    def test_unknown_model_needs_prices(self):
        with self.assertRaises(llmnames.UsageError):
            llmnames.prices("some-model", None, None)
        self.assertEqual(llmnames.prices("some-model", 1.0, 2.0), (1.0, 2.0))
        self.assertEqual(llmnames.prices("luna", None, None), llmnames.prices("gpt-6-luna", None, None))


class Sampling(Base):
    def test_sample_is_evenly_spread_and_deterministic(self):
        a = llmnames.pick(self.image, 65, None, 2)
        self.assertEqual(a, llmnames.pick(self.image, 65, None, 2))
        self.assertEqual([r.addr for r in a], [0x81000000, 0x81000300])
        self.assertEqual([r.addr for r in llmnames.pick(self.image, 65, {0x81000100}, None)], [0x81000100])


def read(path):
    with open(path) as f:
        return f.read()


def shutil_rm(path):
    import shutil
    shutil.rmtree(path, ignore_errors=True)


class Wire(unittest.TestCase):
    """The client against a local server that speaks the two wire formats."""

    TOKEN = "tok-secret-123"

    def serve(self, handler):
        srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.shutdown)
        self.addCleanup(srv.server_close)
        return "http://127.0.0.1:%d" % srv.server_address[1]

    def handler(self, script):
        seen = script["seen"] = []

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_POST(self):
                n = int(self.headers["Content-Length"])
                seen.append((self.path, self.headers.get("Authorization"), json.loads(self.rfile.read(n))))
                status, headers, body = script["replies"].pop(0)
                self.send_response(status)
                for k, v in headers.items():
                    self.send_header(k, v)
                self.end_headers()
                self.wfile.write(body.encode())
        return H

    def test_anthropic(self):
        script = {"replies": [(200, {}, json.dumps({"content": [{"type": "text", "text": "{}"}], "usage": {"input_tokens": 7, "output_tokens": 3}}))]}
        c = cl.secret-storeClient("claude-haiku-4-5", self.serve(self.handler(script)), self.TOKEN)
        r = c.complete("sys", "usr", {}, 100)
        self.assertEqual((r.text, r.input_tokens, r.output_tokens), ("{}", 7, 3))
        path, auth, body = script["seen"][0]
        self.assertEqual((path, auth, body["model"], body["system"]), ("/v1/messages", "Bearer " + self.TOKEN, "claude-haiku-4-5", "sys"))

    def test_the_reply_carries_the_call_time(self):
        script = {"replies": [(200, {}, json.dumps({"content": [{"type": "text", "text": "{}"}], "usage": {}}))]}
        c = cl.secret-storeClient("claude-haiku-5-5", self.serve(self.handler(script)), self.TOKEN)
        r = c.complete("sys", "usr", {}, 100)
        self.assertGreaterEqual(r.seconds, 0.0)
        self.assertLess(r.seconds, 30)

    def test_the_model_list_joins_both_wire_formats(self):
        seen = []

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                seen.append((self.path, self.headers.get("Authorization"), self.headers.get("anthropic-version")))
                ids = ["claude-opus-5-6", "claude-haiku-5-5"] if self.headers.get("anthropic-version") else ["gpt-6-luna", "gpt-6.2-sol"]
                self.send_response(200)
                self.end_headers()
                self.wfile.write(json.dumps({"data": [{"id": i} for i in ids]}).encode())
        c = cl.secret-storeClient("x", self.serve(H), self.TOKEN)
        self.assertEqual(c.list_models(), ["claude-haiku-5-5", "claude-opus-5-6", "gpt-6-luna", "gpt-6.2-sol"])
        self.assertEqual({a for _, a, _ in seen}, {"Bearer " + self.TOKEN})
        self.assertEqual(sorted(v is not None for _, _, v in seen), [False, True])

    def test_openai_stream(self):
        done = {"type": "response.completed", "response": {"usage": {"input_tokens": 11, "output_tokens": 4}, "output": [
            {"type": "message", "content": [{"type": "output_text", "text": "{\"a\":1}"}]}]}}
        sse = "event: x\ndata: %s\n\ndata: %s\n\n" % (json.dumps({"type": "response.output_text.delta", "delta": "{"}), json.dumps(done))
        script = {"replies": [(200, {"Content-Type": "text/event-stream"}, sse)]}
        c = cl.secret-storeClient("gpt-6-luna", self.serve(self.handler(script)), self.TOKEN)
        r = c.complete("sys", "usr", {"type": "object"}, 100)
        self.assertEqual((r.text, r.input_tokens, r.output_tokens), ('{"a":1}', 11, 4))
        path, _, body = script["seen"][0]
        self.assertEqual((path, body["stream"], body["store"], body["max_output_tokens"]), ("/v1/responses", True, False, 100))
        self.assertEqual(body["text"]["format"]["schema"], {"type": "object"})

    def test_rate_limit_waits_then_succeeds_and_nothing_else_retries(self):
        ok = (200, {}, json.dumps({"content": [{"type": "text", "text": "x"}], "usage": {}}))
        script = {"replies": [(429, {"Retry-After": "2"}, "slow"), ok]}
        waits = []
        c = cl.secret-storeClient("claude-haiku-4-5", self.serve(self.handler(script)), self.TOKEN, sleep=waits.append)
        self.assertEqual(c.complete("s", "u", {}, 10).text, "x")
        self.assertEqual(waits, [2.0])
        script2 = {"replies": [(500, {}, "boom %s" % self.TOKEN), ok]}
        c2 = cl.secret-storeClient("claude-haiku-4-5", self.serve(self.handler(script2)), self.TOKEN, sleep=waits.append)
        with self.assertRaises(cl.ApiError) as ctx:
            c2.complete("s", "u", {}, 10)
        self.assertEqual(len(script2["seen"]), 1)
        self.assertNotIn(self.TOKEN, str(ctx.exception))
        self.assertIn("HTTP 500", str(ctx.exception))

    def test_rate_limit_gives_up(self):
        script = {"replies": [(429, {}, "slow")] * 4}
        c = cl.secret-storeClient("claude-haiku-4-5", self.serve(self.handler(script)), self.TOKEN, sleep=lambda s: None)
        with self.assertRaises(cl.ApiError):
            c.complete("s", "u", {}, 10)
        self.assertEqual(len(script["seen"]), 4)

    def test_environment_is_required(self):
        keys = ("secret-store_BASE_URL", "secret-store_TOKEN", "secret-store_OP_REF")
        old = {k: os.environ.pop(k, None) for k in keys}
        self.addCleanup(lambda: os.environ.update({k: v for k, v in old.items() if v}))
        with self.assertRaisesRegex(cl.ApiError, "secret-store_BASE_URL"):
            cl.secret-storeClient("gpt-6-luna")
        os.environ["secret-store_BASE_URL"] = "http://127.0.0.1:1"
        with self.assertRaisesRegex(cl.ApiError, "secret-store_TOKEN"):
            cl.secret-storeClient("gpt-6-luna")


class OpToken(unittest.TestCase):
    """The token falls back to `op read` of secret-store_OP_REF; secret-store_TOKEN wins, and nothing prints the value."""

    SECRET = "op-secret-456"

    def setUp(self):
        keys = ("secret-store_BASE_URL", "secret-store_TOKEN", "secret-store_OP_REF")
        old = {k: os.environ.pop(k, None) for k in keys}
        self.addCleanup(lambda: [os.environ.pop(k, None) for k in keys] and os.environ.update({k: v for k, v in old.items() if v}))
        os.environ["secret-store_BASE_URL"] = "http://127.0.0.1:1"
        self.argv = []

    def op(self, code=0, out=None, err=""):
        def run(argv, **kw):
            self.argv.append((argv, kw))
            return subprocess.CompletedProcess(argv, code, (self.SECRET + "\n") if out is None else out, err)
        return run

    def test_op_read_supplies_the_token(self):
        os.environ["secret-store_OP_REF"] = "op://Vault/item/field"
        c = cl.secret-storeClient("gpt-6-luna", op_run=self.op())
        self.assertEqual(c.token, self.SECRET)
        self.assertEqual(self.argv[0][0], ["op", "read", "--no-newline", "op://Vault/item/field"])

    def test_the_environment_token_overrides_op(self):
        os.environ["secret-store_OP_REF"] = "op://Vault/item/field"
        os.environ["secret-store_TOKEN"] = "env-token"
        c = cl.secret-storeClient("gpt-6-luna", op_run=self.op())
        self.assertEqual((c.token, self.argv), ("env-token", []))

    def test_op_failure_is_reported_without_the_value(self):
        os.environ["secret-store_OP_REF"] = "op://Vault/item/field"
        with self.assertRaises(cl.ApiError) as ctx:
            cl.secret-storeClient("gpt-6-luna", op_run=self.op(1, self.SECRET, "no active session"))
        self.assertIn("no active session", str(ctx.exception))
        self.assertNotIn(self.SECRET, str(ctx.exception))

    def test_an_empty_op_reply_is_an_error(self):
        os.environ["secret-store_OP_REF"] = "op://Vault/item/field"
        with self.assertRaisesRegex(cl.ApiError, "empty"):
            cl.secret-storeClient("gpt-6-luna", op_run=self.op(0, "\n"))

    def test_nothing_set_names_both_ways(self):
        with self.assertRaisesRegex(cl.ApiError, "secret-store_TOKEN.*secret-store_OP_REF"):
            cl.secret-storeClient("gpt-6-luna", op_run=self.op())
        self.assertEqual(self.argv, [])


class GroupFake(Fake):
    """Answers a group prompt with one name per listed routine, and a single-routine prompt as Fake does."""

    def complete(self, system, user, schema, max_output):
        if "name them together" not in system:
            return Fake.complete(self, system, user, schema, max_output)
        with self.lock:
            self.calls += 1
            self.prompts.append((system, user))
        addrs = re.findall(r"^address: 0x([0-9a-f]+)$", user, re.M)
        rows = [{"address": "0x" + a, "name": "grouped_" + a, "summary": "s", "params": []} for a in addrs]
        return cl.Reply(json.dumps({"routines": rows}), self.in_tok, self.out_tok)


class Cli(Base):
    def test_end_to_end_one_call_per_routine(self):
        out = os.path.join(self.tmp.name, "names.json")
        fake = Fake()
        with contextlib.redirect_stdout(io.StringIO()):
            rc = llmnames.main([self.dir, "-o", out, "--cache", self.cache, "--mode", "routine"], client_factory=lambda model: fake)
        self.assertEqual(rc, 0)
        doc = json.loads(read(out))
        self.assertEqual(doc["model"], "gpt-6-luna")
        self.assertEqual(doc["image"], "o2")
        self.assertEqual(len(doc["names"]), 3)
        rep = json.loads(read(out + ".report.json"))
        p = llmnames.PRICES["gpt-6-luna"]
        self.assertEqual(rep["spent_usd"], round(3 * (100 * p[0] + 20 * p[1]) / 1e6, 6))
        self.assertEqual((rep["calls"], rep["cached"]), (3, 0))

    def test_cluster_naming_is_the_default(self):
        out = os.path.join(self.tmp.name, "names.json")
        fake = GroupFake()
        with contextlib.redirect_stdout(io.StringIO()):
            rc = llmnames.main([self.dir, "-o", out, "--cache", self.cache], client_factory=lambda model: fake)
        self.assertEqual(rc, 0)
        doc = json.loads(read(out))
        self.assertEqual(fake.calls, 1)                                    # the three routines are one group
        self.assertEqual(sorted(doc["names"]), ["0x81000000", "0x81000100", "0x81000300"])
        self.assertEqual(doc["names"]["0x81000100"]["name"], "grouped_81000100")
        self.assertIn("uart_putc", fake.prompts[0][1])                       # the named member is shown as a neighbour

    def test_a_routine_with_no_cluster_is_named_alone(self):
        d = os.path.join(self.tmp.name, "solo")
        make_image(d, ROUTINES + [(0x83000000, "fn_83000000", None, None, "    a0")])
        out = os.path.join(self.tmp.name, "solo.json")
        fake = GroupFake()
        with contextlib.redirect_stdout(io.StringIO()):
            rc = llmnames.main([d, "-o", out, "--cache", self.cache], client_factory=lambda model: fake)
        self.assertEqual(rc, 0)
        doc = json.loads(read(out))
        self.assertEqual(fake.calls, 2)
        self.assertEqual(doc["names"]["0x83000000"]["name"], "named_83000000")

    def test_dry_run_sends_nothing(self):
        fake = Fake()
        with contextlib.redirect_stdout(io.StringIO()) as buf:
            rc = llmnames.main([self.dir, "--dry-run", "--cache", self.cache, "--mode", "routine"], client_factory=lambda model: fake)
        self.assertIn("3 routines to name", buf.getvalue())
        self.assertEqual((rc, fake.calls), (0, 0))


if __name__ == "__main__":
    unittest.main()
